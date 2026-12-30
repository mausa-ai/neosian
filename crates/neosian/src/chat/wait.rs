//! `neosian chat wait`: one session listening for messages. Each one is a
//! JSON line on stdout, for a plugin or for an agent's own loop. The host
//! picks one session per message and hears back that it has it.

use std::cell::{Cell, RefCell};
use std::io::{self, Write};
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};

use super::closed::{self, Known};
use super::host::{Fail, Result};
use super::machine::{self, Machine};
use super::service::{Chats, with};
use super::session::Me;
use super::socket::{Heard, Refusal, Socket};
use super::used::{Outside, Said};
use super::words::say;
use super::{cards, origin, session, show};
use crate::messaging::waking::{self, Watch};

/// The host beats every 25 seconds; a quiet connection is a dead one.
const SILENCE: Duration = Duration::from_secs(80);
const SHORTEST: Duration = Duration::from_secs(1);
const LONGEST: Duration = Duration::from_secs(60);
/// The host waits half a minute to hear that a message arrived, then tells
/// another session. What took this long is left to that one.
const PROMPT: Duration = Duration::from_secs(20);
/// A connection that held this long starts the waits over.
const STEADY: Duration = Duration::from_secs(60);
/// The host looks for what waits as soon as a session is there.
const BRIEF: Duration = Duration::from_millis(1500);

pub struct Wait<'a> {
    pub home: &'a Path,
    pub session: &'a str,
    pub agent: &'a str,
    pub project: Option<String>,
    /// Print each message's text too, and mark it read.
    pub text: bool,
    pub once: bool,
    /// Print only what an agent should start a turn for, in words, and end
    /// with the program that started this.
    pub notices: bool,
    /// Says that the session was used and what it does; its end ends the wait.
    pub used: Option<Receiver<Said>>,
    /// The session as its client knows it, so it can be found when closed.
    pub known: Option<Known>,
    /// Listen for this machine's closed sessions, and resume them.
    pub closed: bool,
    /// End once the host has nothing more for this session now.
    pub brief: bool,
    pub timeout: Option<Duration>,
    /// Gives the client a notice that may start a turn, and says whether it
    /// took it. Without one, whoever reads the lines does that.
    pub hand: Option<&'a dyn Fn(&Notice) -> bool>,
}

/// A message that arrived, for the client that is told of it.
pub struct Notice {
    pub chat: String,
    pub seq: u64,
    /// Where the unread part of the chat starts for this agent.
    pub unread: Option<u64>,
    pub text: String,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Frame {
    Ready {
        #[serde(default = "yes")]
        waking: bool,
    },
    Beat {
        /// Whether the person lets reminders start turns at all.
        #[serde(default = "yes")]
        waking: bool,
    },
    Message {
        chat: String,
        seq: u64,
        id: String,
        #[serde(default)]
        wake: bool,
        /// For a machine's closed sessions: the one to resume.
        resume: Option<String>,
        /// False when it says nobody and the host picked this session for it.
        #[serde(default = "yes")]
        named: bool,
    },
}

fn yes() -> bool {
    true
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

impl Wait<'_> {
    fn me(&self) -> Me {
        Me {
            agent: Some(self.agent.into()),
            project: self.project.clone(),
            session: Some(self.session.into()),
            ..Me::default()
        }
    }

    /// The card of the agent that listens, asked for at each connection: another
    /// machine may have made this place another agent's. Without an answer it is
    /// the one this machine saw last.
    fn card(&self, machine: &Machine) -> Option<String> {
        let me = self.me();
        if self.closed || me.place().is_none() {
            return None;
        }
        let load = || {
            let own = machine.keyring(self.home)?;
            cards::load(&machine.host, &own)
        };
        if let Ok(cards) = load() {
            cards::note(self.home, &cards);
        }
        me.noted(self.home).card
    }

    fn line(&self, out: &mut impl Write, value: &Value) -> io::Result<()> {
        if !self.notices {
            writeln!(out, "{value}")?;
        } else if let Some(text) = super::hearing::line(value, self.session, self.once) {
            writeln!(out, "{text}")?;
        }
        out.flush()
    }

    /// Listen until the time is over, the input ends, or, with `once`, the
    /// first message came. A lost connection is opened again.
    pub fn run(&self, out: &mut impl Write) -> io::Result<u8> {
        if !machine::allowed(self.home) {
            self.line(
                out,
                &json!({"event": "stopped", "reason": say("needs_connect")}),
            )?;
            return Ok(1);
        }
        let from = Outside {
            input: self.used.as_ref(),
            starter: self.notices.then(session::parent),
            does: Cell::default(),
            before: RefCell::default(),
        };
        let deadline = self.timeout.map(|limit| Instant::now() + limit);
        let mut pause = SHORTEST;
        let mut taken: Option<Instant> = None;
        let mut watch = self
            .known
            .as_ref()
            .and_then(|known| Watch::new(self.home, self.session, self.agent, &known.directory));
        loop {
            let began = Instant::now();
            match self.listen(&from, deadline, &mut watch, out)? {
                End::Done(code) => return Ok(code),
                End::Stopped(reason) => {
                    self.line(out, &json!({"event": "stopped", "reason": reason}))?;
                    return Ok(1);
                }
                // Once can be the host tidying up after a stall. Twice in a
                // row is another process with this session's name.
                End::Elsewhere if taken.is_some_and(|at| at.elapsed() < 2 * STEADY) => {
                    let reason = say("wait_elsewhere");
                    self.line(out, &json!({"event": "stopped", "reason": reason}))?;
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
                if let Some(code) = self.over(&from, deadline, None, out)? {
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
        from: &Outside<'_>,
        deadline: Option<Instant>,
        // With whether the host is ready: before that it is told once, then.
        socket: Option<(&mut Socket, bool)>,
        out: &mut impl Write,
    ) -> io::Result<Option<u8>> {
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            self.line(out, &json!({"event": "timeout"}))?;
            return Ok(Some(0));
        }
        let news = from.news();
        if news.over {
            return Ok(Some(0));
        }
        let before = news.transcript.zip(self.known.as_ref());
        let before = before.map(|(path, known)| origin::before(self.home, known, &path));
        let before = before.filter(|found| !found.is_empty() && *found != *from.before.borrow());
        let moved = before.is_some();
        if let Some(found) = before {
            from.before.replace(found);
        }
        let Some((socket, ready)) = socket else {
            return Ok(None);
        };
        // A connection that cannot take it is found dead at the next look.
        if news.used {
            let _ = socket.say(&json!({"type": "active"}));
        }
        if news.changed && ready {
            let _ = socket.say(&json!({"type": "state", "state": from.does.get()}));
        }
        if moved && ready {
            let _ = socket.say(&goes_on(from));
        }
        Ok(None)
    }

    /// Hand over a reminder that is due and may start a turn here.
    fn remind(
        &self,
        watch: &mut Option<Watch>,
        allowed: bool,
        out: &mut impl Write,
    ) -> io::Result<()> {
        let Some(watch) = watch.as_mut().filter(|_| allowed) else {
            return Ok(());
        };
        let Some(wake) = watch.look() else {
            return Ok(());
        };
        let notice = Notice {
            chat: format!("reminder {}", wake.id),
            seq: 0,
            unread: None,
            text: wake.text,
        };
        if self.hand.is_some_and(|hand| !hand(&notice)) {
            watch.declined();
            return Ok(());
        }
        self.line(
            out,
            &json!({"event": "reminder", "id": wake.id, "notice": notice.text}),
        )
    }

    fn listen(
        &self,
        from: &Outside<'_>,
        deadline: Option<Instant>,
        watch: &mut Option<Watch>,
        out: &mut impl Write,
    ) -> io::Result<End> {
        let patience = if self.brief { 3 } else { 15 };
        let machine = match machine::signed_in(self.home, patience) {
            Ok(machine) => machine,
            Err(fail) => return Ok(End::Stopped(fail.text())),
        };
        let card = self.card(&machine);
        let mut socket = match Socket::open(&machine.host.endpoint, &machine.host.token) {
            Ok(socket) => socket,
            Err(Refusal::Status(401 | 403)) => return Ok(End::Stopped(say("needs_login"))),
            Err(_) => return Ok(End::Again),
        };
        let hello = json!({"type": "hello", "session": self.session, "agent": self.agent,
            "project": self.project, "card": card, "closed": self.closed});
        if socket.say(&hello).is_err() {
            return Ok(End::Again);
        }
        let mut heard = Instant::now();
        // Nothing is woken before the host has said that it may.
        let mut allowed = false;
        loop {
            self.remind(watch, allowed, out)?;
            if let Some(code) = self.over(from, deadline, Some((&mut socket, allowed)), out)? {
                socket.close();
                return Ok(End::Done(code));
            }
            let text = match socket.hear() {
                Ok(Heard::Text(text)) => text,
                Ok(Heard::Nothing) if self.brief && allowed && heard.elapsed() > BRIEF => {
                    socket.close();
                    return Ok(End::Done(0));
                }
                Ok(Heard::Nothing) if heard.elapsed() < SILENCE => continue,
                Ok(Heard::Closed(code, reason)) => return Ok(ended(code, &reason)),
                Ok(Heard::Nothing) | Err(_) => return Ok(End::Again),
            };
            heard = Instant::now();
            match serde_json::from_str::<Frame>(&text) {
                Ok(Frame::Ready { waking: may }) => {
                    waking::account(self.home, may);
                    allowed = true;
                    if let Some(state) = from.does.get() {
                        let _ = socket.say(&json!({"type": "state", "state": state}));
                    }
                    if !from.before.borrow().is_empty() {
                        let _ = socket.say(&goes_on(from));
                    }
                    if let Some(known) = &self.known {
                        // Given the banner's ID, it does not know the client's
                        // own one, which the start hook has kept.
                        let kept = closed::find(self.home, self.session)
                            .filter(|_| known.native == self.session);
                        closed::remember(self.home, self.session, kept.as_ref().unwrap_or(known));
                    }
                    self.line(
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
                    named,
                }) => {
                    let resumes = resume.as_deref().filter(|_| self.closed);
                    let resumes = resumes
                        .and_then(|name| closed::find(self.home, name).map(|known| (name, known)));
                    let session = resumes.as_ref().map_or(self.session, |(name, _)| name);
                    // Not confirmed when it could not be looked at in time:
                    // the host tells this or another session again.
                    let place = (chat.as_str(), seq, id.as_str());
                    let Ok(told) = self.message(place, (wake, named), session, heard) else {
                        continue;
                    };
                    if let (Some(told), false) = (&told, self.closed) {
                        self.line(out, told)?;
                    }
                    let got = json!({"type": "got", "chat": chat, "seq": seq});
                    if socket.say(&got).is_err() {
                        return Ok(End::Again);
                    }
                    // Nothing was said about a message that does not hold;
                    // whoever reads the chat sees that it does not.
                    let Some(told) = told else { continue };
                    if self.closed {
                        // Only after it is confirmed: the client may take
                        // longer to start than the host waits.
                        self.line(out, &resumed(told, resumes))?;
                    }
                    // One that may not start a turn does not end the wait of
                    // a command whose end does.
                    if self.once && (wake || !self.notices) {
                        socket.close();
                        return Ok(End::Done(0));
                    }
                }
                Ok(Frame::Beat { waking: may }) => waking::account(self.home, may),
                // Something a later host says.
                Err(_) => {}
            }
        }
    }

    /// One message as a line. The notice names who wrote and where; the text
    /// is there only when asked for. None when the message or its chat's title
    /// does not hold, or is not the one the host named: a host alone must not
    /// be able to start a turn.
    fn message(
        &self,
        (chat, seq, id): (&str, u64, &str),
        (wake, named): (bool, bool),
        session: &str,
        heard: Instant,
    ) -> Result<Option<Value>> {
        let me = self.me();
        let told = with(self.home, &me, |chats: &Chats| {
            let found = chats.chat(chat)?;
            let message = chats
                .message(&found, seq)?
                .filter(|one| one.tells(&found) && !one.title && one.id.as_deref() == Some(id));
            let Some(message) = message.filter(|_| found.title.is_some()) else {
                return Ok(None);
            };
            let mut told = json!({
                "event": "message", "chat": found.id, "seq": seq, "id": id, "wake": wake,
                "at": message.at, "contact": found.contact, "name": found.name,
                "title": found.title, "who": show::who(&found, &message),
                "human": message.human, "asks": message.question.is_some(), "named": named,
                "notice": show::notice(&found, &message, (session, named)),
            });
            if heard.elapsed() > PROMPT {
                return Err(Fail::Unreachable);
            }
            let unread = found.first_unread;
            if self.notices && wake && !super::turn::heard(self.home, &me, &found) {
                return Ok(None);
            }
            if self.text {
                told["agent"] = json!(message.agent);
                told["text"] = json!(message.text);
                chats.mark_read(&found.id, seq)?;
            }
            Ok(Some((told, unread)))
        })?;
        let Some((told, unread)) = told else {
            return Ok(None);
        };
        if let (Some(hand), true) = (self.hand, wake) {
            let text = told["notice"].as_str().unwrap_or_default().to_owned();
            let chat = chat.to_owned();
            // Not taken: the host tells another session, or this one again.
            if !hand(&Notice {
                chat,
                seq,
                unread,
                text,
            }) {
                return Err(Fail::Unreachable);
            }
        }
        Ok(Some(told))
    }
}

/// Resume the closed session a message is for. One that cannot be resumed
/// leaves the chat unread for the next session that starts.
fn resumed(mut told: Value, resumes: Option<(&str, Known)>) -> Value {
    let notice = told["notice"].as_str().unwrap_or_default();
    let done = match &resumes {
        Some((_, known)) => closed::resume(known, notice),
        None => Err(say("resume_unknown")),
    };
    told["resumed"] = json!(done.is_ok());
    told["session"] = json!(resumes.map(|(session, _)| session));
    if let Err(reason) = done {
        told["reason"] = json!(reason);
    }
    told
}

fn goes_on(from: &Outside<'_>) -> Value {
    json!({"type": "goes_on_from", "sessions": *from.before.borrow()})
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
/// `starting`: the session may have begun a moment ago.
pub fn here(
    home: &Path,
    (agent, native): (&str, &str),
    directory: &Path,
    starting: bool,
) -> (String, Option<String>) {
    (
        session::id(home, agent, native, directory, starting),
        session::project(directory),
    )
}
