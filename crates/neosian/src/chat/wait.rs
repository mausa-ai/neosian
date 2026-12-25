//! `neosian chat wait`: one session listening for messages. Each one is a
//! JSON line on stdout, for a plugin or for an agent's own loop. The host
//! picks one session per message and hears back that it has it.

use std::io::{self, BufRead, Write};
use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};

use super::closed::{self, Known};
use super::host::{Fail, Result};
use super::machine::{self, Machine};
use super::service::{Chats, with};
use super::socket::{Heard, Refusal, Socket};
use super::words::say;
use super::{session, show};

/// The host beats every 25 seconds; a quiet connection is a dead one.
const SILENCE: Duration = Duration::from_secs(80);
const SHORTEST: Duration = Duration::from_secs(1);
const LONGEST: Duration = Duration::from_secs(60);
/// A connection that held this long starts the waits over.
const STEADY: Duration = Duration::from_secs(60);

pub struct Wait<'a> {
    pub home: &'a Path,
    pub session: &'a str,
    pub agent: &'a str,
    pub project: Option<String>,
    /// Print each message's text too, and mark it read.
    pub text: bool,
    pub once: bool,
    /// Follow stdin: a line says the session was used, its end ends the wait.
    pub attached: bool,
    /// The session as its client knows it, so it can be found when closed.
    pub known: Option<Known>,
    /// Listen for this machine's closed sessions, and resume them.
    pub closed: bool,
    pub timeout: Option<Duration>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Frame {
    Ready,
    Beat,
    Message {
        chat: String,
        seq: u64,
        id: String,
        #[serde(default)]
        wake: bool,
        /// For a machine's closed sessions: the one to resume.
        resume: Option<String>,
    },
}

/// How one connection ended.
enum End {
    /// Finished, with this exit code.
    Done(u8),
    /// Try again after a while.
    Again,
    /// Something only a person can change.
    Stopped(String),
    /// The host says this session listens on another connection.
    Elsewhere,
}

fn used(attached: bool) -> Option<Receiver<()>> {
    attached.then(|| {
        let (tell, told) = channel();
        std::thread::spawn(move || {
            for line in io::stdin().lock().lines() {
                if line.is_err() || tell.send(()).is_err() {
                    return;
                }
            }
        });
        told
    })
}

fn line(out: &mut impl Write, value: &Value) -> io::Result<()> {
    writeln!(out, "{value}")?;
    out.flush()
}

impl Wait<'_> {
    /// Listen until the time is over, the input ends, or, with `once`, the
    /// first message came. A lost connection is opened again.
    pub fn run(&self, out: &mut impl Write) -> io::Result<u8> {
        if !machine::allowed(self.home) {
            line(
                out,
                &json!({"event": "stopped", "reason": say("needs_connect")}),
            )?;
            return Ok(1);
        }
        let input = used(self.attached);
        let deadline = self.timeout.map(|limit| Instant::now() + limit);
        let mut pause = SHORTEST;
        let mut taken: Option<Instant> = None;
        loop {
            let began = Instant::now();
            match self.listen(input.as_ref(), deadline, out)? {
                End::Done(code) => return Ok(code),
                End::Stopped(reason) => {
                    line(out, &json!({"event": "stopped", "reason": reason}))?;
                    return Ok(1);
                }
                // Once can be the host tidying up after a stall. Twice in a
                // row is another process with this session's name.
                End::Elsewhere if taken.is_some_and(|at| at.elapsed() < 2 * STEADY) => {
                    let reason = say("wait_elsewhere");
                    line(out, &json!({"event": "stopped", "reason": reason}))?;
                    return Ok(1);
                }
                End::Elsewhere => taken = Some(Instant::now()),
                End::Again => {}
            }
            if began.elapsed() > STEADY {
                pause = SHORTEST;
            }
            // Half of it at random, so a restarted host is not met by every
            // session at once.
            let spread = u32::from(super::crypto::random::<1>()[0]) + 256;
            let until = Instant::now() + pause * spread / 512;
            while Instant::now() < until {
                if let Some(code) = self.over(input.as_ref(), deadline, None, out)? {
                    return Ok(code);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            pause = (pause * 2).min(LONGEST);
        }
    }

    /// Whether the wait is over; tells the host of use on the way.
    fn over(
        &self,
        input: Option<&Receiver<()>>,
        deadline: Option<Instant>,
        socket: Option<&mut Socket>,
        out: &mut impl Write,
    ) -> io::Result<Option<u8>> {
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            line(out, &json!({"event": "timeout"}))?;
            return Ok(Some(0));
        }
        let mut active = false;
        if let Some(input) = input {
            loop {
                match input.try_recv() {
                    Ok(()) => active = true,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return Ok(Some(0)),
                }
            }
        }
        if let Some(socket) = socket.filter(|_| active) {
            // A connection that cannot take it is found dead at the next look.
            let _ = socket.say(&json!({"type": "active"}));
        }
        Ok(None)
    }

    fn listen(
        &self,
        input: Option<&Receiver<()>>,
        deadline: Option<Instant>,
        out: &mut impl Write,
    ) -> io::Result<End> {
        let Machine { state: _, host } = match machine::signed_in(self.home, 15) {
            Ok(machine) => machine,
            Err(fail) => return Ok(End::Stopped(fail.text())),
        };
        let mut socket = match Socket::open(&host.endpoint, &host.token) {
            Ok(socket) => socket,
            Err(Refusal::Status(401 | 403)) => return Ok(End::Stopped(say("needs_login"))),
            Err(_) => return Ok(End::Again),
        };
        let hello = json!({"type": "hello", "session": self.session, "agent": self.agent,
            "project": self.project, "closed": self.closed});
        if socket.say(&hello).is_err() {
            return Ok(End::Again);
        }
        let mut heard = Instant::now();
        loop {
            if let Some(code) = self.over(input, deadline, Some(&mut socket), out)? {
                socket.close();
                return Ok(End::Done(code));
            }
            let text = match socket.hear() {
                Ok(Heard::Text(text)) => text,
                Ok(Heard::Nothing) if heard.elapsed() < SILENCE => continue,
                Ok(Heard::Closed(code, reason)) => return Ok(ended(code, &reason)),
                Ok(Heard::Nothing) | Err(_) => return Ok(End::Again),
            };
            heard = Instant::now();
            match serde_json::from_str::<Frame>(&text) {
                Ok(Frame::Ready) => {
                    if let Some(known) = &self.known {
                        closed::remember(self.home, self.session, known);
                    }
                    line(
                        out,
                        &json!({"event": "ready", "session": self.session, "agent": self.agent,
                            "project": self.project}),
                    )?;
                }
                Ok(Frame::Message {
                    chat,
                    seq,
                    id,
                    wake,
                    resume,
                }) => {
                    let told = match self.told(&chat, seq, &id, (wake, resume.as_deref())) {
                        Ok(told) => told,
                        // Not confirmed: after half a minute the host tells
                        // this or another session again.
                        Err(_) => continue,
                    };
                    line(out, &told)?;
                    let got = json!({"type": "got", "chat": chat, "seq": seq});
                    if socket.say(&got).is_err() {
                        return Ok(End::Again);
                    }
                    if self.once {
                        socket.close();
                        return Ok(End::Done(0));
                    }
                }
                // A beat, or something a later host says.
                Ok(Frame::Beat) | Err(_) => {}
            }
        }
    }

    /// One message as a line. The notice names who wrote and where; the text
    /// is there only when asked for.
    fn told(
        &self,
        chat: &str,
        seq: u64,
        id: &str,
        (wake, resume): (bool, Option<&str>),
    ) -> Result<Value> {
        let told = self.message((chat, seq, id), wake, resume.unwrap_or(self.session))?;
        let Some(session) = resume.filter(|_| self.closed) else {
            return Ok(told);
        };
        // Told either way: a session that cannot be resumed leaves the chat
        // unread for the next one that starts.
        let notice = told["notice"].as_str().unwrap_or_default();
        let resumed = match closed::find(self.home, session) {
            Some(known) => closed::resume(&known, notice),
            None => Err(say("resume_unknown")),
        };
        let mut told = told;
        told["resumed"] = json!(resumed.is_ok());
        told["session"] = json!(session);
        if let Err(reason) = resumed {
            told["reason"] = json!(reason);
        }
        Ok(told)
    }

    fn message(
        &self,
        (chat, seq, id): (&str, u64, &str),
        wake: bool,
        session: &str,
    ) -> Result<Value> {
        with(self.home, |chats: &Chats| {
            let found = chats.chat(chat)?;
            let mut told = json!({
                "event": "message", "chat": found.id, "seq": seq, "id": id, "wake": wake,
                "contact": found.contact, "name": found.name, "title": found.title,
                "notice": show::notice(&found, session),
            });
            if self.text {
                let message = chats.message(&found, seq)?;
                let message = message.ok_or_else(|| Fail::said("nothing_said"))?;
                told["verified"] = json!(message.verified);
                told["agent"] = json!(message.agent);
                told["text"] = json!(message.text);
                chats.mark_read(&found.id, seq, Some(self.session))?;
            }
            Ok(told)
        })
    }
}

/// What the host's close means: a machine that is signed out or may not read
/// yet does not change by trying again.
fn ended(code: u16, reason: &str) -> End {
    match code {
        4401 if reason.contains("elsewhere") => End::Elsewhere,
        4401 => End::Stopped(say("needs_login")),
        4409 => End::Stopped(say("needs_connect")),
        4400 => End::Stopped(say("code_validation_error")),
        _ => End::Again,
    }
}

/// The session a client's own ID names, and the directory's project.
pub fn here(agent: &str, native: &str, directory: &Path) -> (String, Option<String>) {
    (
        session::id(agent, native, directory),
        session::project(directory),
    )
}
