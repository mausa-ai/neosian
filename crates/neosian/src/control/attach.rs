//! `neosian remote attach`: beside one open session, started by the session's
//! own plugin and ended with it. The plugin says what the session does on
//! standard input, and reads what the person sent on standard output; there is
//! no other way in. The connection goes to the host the machine is signed in to.
//! For an agent that neosian starts itself, `beside` does the same in a thread.

use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError, channel};
use std::time::{Duration, Instant};

use clap::Args;
use serde::Deserialize;
use serde_json::{Value, json};

use super::kept::{Given, Kept, PROMPT, hex};
use super::words::{say, why};
use super::{signed_in, switch};
use crate::chat::crypto::{random, sha256};
use crate::chat::socket::{Heard, Refusal, Socket};

/// The host's frames, with room for a prompt written as JSON.
const FRAME: usize = 256 * 1024;
/// The host beats every 25 seconds; a quiet connection is a dead one.
const SILENCE: Duration = Duration::from_secs(80);
/// A page that has everything is told so after this long, and asks again.
const PATIENCE: Duration = Duration::from_secs(20);
/// A page that has not asked for this long is not there any more.
const LEFT: Duration = Duration::from_secs(30);
/// One look at the connection, while a page waits for news and while none does.
const CLOSE: Duration = Duration::from_millis(50);
const QUIET: Duration = Duration::from_millis(500);
/// How soon it is seen that remote control was turned off here.
const SWITCH: Duration = Duration::from_secs(1);
const SHORTEST: Duration = Duration::from_secs(1);
const LONGEST: Duration = Duration::from_secs(60);
const STEADY: Duration = Duration::from_secs(60);

#[derive(Args)]
pub struct Attach {
    /// The agent, such as claude-code.
    #[arg(long)]
    agent: String,
    /// The client's own ID of the open session.
    #[arg(long)]
    session: String,
    /// The directory it works in (default: the current one).
    #[arg(long)]
    folder: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Frame {
    Ready,
    Beat,
    Read {
        watch: String,
        run: Option<String>,
        after: u64,
    },
    Prompt {
        id: String,
        body: String,
    },
    Stop,
    Answer {
        body: String,
    },
}

#[derive(Deserialize)]
struct Prompt {
    text: String,
}

#[derive(Deserialize)]
struct Answer {
    ask: String,
    allow: bool,
    #[serde(default)]
    answers: Option<BTreeMap<String, String>>,
}

/// What a page asked for last, and when.
struct Asked {
    run: Option<String>,
    after: u64,
    at: Instant,
    answered: bool,
}

enum End {
    Again,
    /// Something only a person can change.
    Stopped(String),
    Elsewhere,
    /// The session is over.
    Over,
}

struct Attached<'a> {
    home: &'a Path,
    agent: &'a str,
    /// The session as the host names it: a hash, so that its own ID stays here.
    name: String,
    lines: Receiver<String>,
    kept: Kept,
    pages: BTreeMap<String, Asked>,
    watched: usize,
    looked: Instant,
}

fn lines() -> Receiver<String> {
    let (tell, told) = channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else { return };
            if tell.send(line).is_err() {
                return;
            }
        }
    });
    told
}

fn put(out: &mut impl Write, value: &Value) -> io::Result<()> {
    writeln!(out, "{value}")?;
    out.flush()
}

pub fn run(home: &Path, args: &Attach, out: &mut impl Write) -> io::Result<u8> {
    let here = args.folder.clone().map_or_else(std::env::current_dir, Ok)?;
    beside(home, (&args.agent, &args.session), &here, lines(), out)
}

/// Be beside the open session `id` of `agent` until `lines`, what it does, end.
pub fn beside(
    home: &Path,
    (agent, id): (&str, &str),
    folder: &Path,
    lines: Receiver<String>,
    out: &mut impl Write,
) -> io::Result<u8> {
    let known = crate::chat::machine::opened(home);
    let session = known.then(|| crate::chat::session::id(home, agent, id, folder, true));
    let folder = folder.file_name().unwrap_or(folder.as_os_str());
    let folder: String = folder.to_string_lossy().chars().take(200).collect();
    let name = sha256(format!("{agent}\0{id}").as_bytes());
    let mut kept = Kept::new(&folder);
    kept.session = session.filter(|name| crate::chat::session::is_name(name));
    Attached {
        home,
        agent,
        name: hex(&name[..16]),
        lines,
        kept,
        pages: BTreeMap::new(),
        watched: 0,
        looked: Instant::now(),
    }
    .run(out)
}

impl Attached<'_> {
    fn run(&mut self, out: &mut impl Write) -> io::Result<u8> {
        let stop = |out: &mut _, reason: String| {
            put(out, &json!({"event": "stopped", "reason": reason})).map(|()| 1)
        };
        if !switch::is_on(self.home) {
            return stop(out, say("off_here"));
        }
        let mut pause = SHORTEST;
        let mut taken: Option<Instant> = None;
        loop {
            let began = Instant::now();
            match self.connected(out)? {
                End::Over => return Ok(0),
                End::Stopped(reason) => return stop(out, reason),
                // Once can be this session's connection from before a stall.
                // Twice in a row is another process with this session.
                End::Elsewhere if taken.is_some_and(|at| at.elapsed() < 2 * STEADY) => {
                    return stop(out, say("elsewhere"));
                }
                End::Elsewhere => taken = Some(Instant::now()),
                End::Again => {}
            }
            self.pages.clear();
            self.watching(out)?;
            if began.elapsed() > STEADY {
                pause = SHORTEST;
            }
            let spread = u32::from(random::<1>()[0]) + 256;
            let until = Instant::now() + pause * spread / 512;
            while Instant::now() < until {
                if let Some(end) = self.hear_session(Duration::from_millis(100)) {
                    return match end {
                        End::Stopped(reason) => stop(out, reason),
                        _ => Ok(0),
                    };
                }
            }
            pause = (pause * 2).min(LONGEST);
        }
    }

    /// Take in what the session did, waiting at most `longest` for it, and look
    /// at this computer's switch now and then.
    fn hear_session(&mut self, longest: Duration) -> Option<End> {
        let mut found = if longest.is_zero() {
            self.lines.try_recv()
        } else {
            let one = self.lines.recv_timeout(longest);
            one.map_err(|error| match error {
                RecvTimeoutError::Timeout => TryRecvError::Empty,
                RecvTimeoutError::Disconnected => TryRecvError::Disconnected,
            })
        };
        loop {
            match found {
                Ok(line) => self.kept.take(&line),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Some(End::Over),
            }
            found = self.lines.try_recv();
        }
        if self.looked.elapsed() < SWITCH {
            return None;
        }
        self.looked = Instant::now();
        (!switch::is_on(self.home)).then(|| End::Stopped(say("off_here")))
    }

    /// Say when the number of pages that follow has changed.
    fn watching(&mut self, out: &mut impl Write) -> io::Result<()> {
        self.pages
            .retain(|_, one| !one.answered || one.at.elapsed() < LEFT);
        if self.watched == self.pages.len() {
            return Ok(());
        }
        self.watched = self.pages.len();
        let status = say(if self.watched > 0 {
            "status_watched"
        } else {
            "status_on"
        });
        put(
            out,
            &json!({"event": "watched", "by": self.watched, "status": status}),
        )
    }

    fn connected(&mut self, out: &mut impl Write) -> io::Result<End> {
        let signed = match signed_in(self.home, 15) {
            Ok(signed) => signed,
            Err(fail) => return Ok(End::Stopped(why(&fail))),
        };
        let address = format!("{}/attach", signed.host.endpoint);
        let mut socket = match Socket::connect(&address, &signed.host.token, FRAME) {
            Ok(socket) => socket,
            Err(Refusal::Status(401 | 403)) => return Ok(End::Stopped(say("off_there"))),
            Err(Refusal::Status(404)) => return Ok(End::Stopped(say("needs_host"))),
            Err(_) => return Ok(End::Again),
        };
        let mut shown = self.kept.shown();
        let mut hello = shown.clone();
        hello["type"] = json!("hello");
        hello["session"] = json!(self.name);
        hello["run"] = json!(self.kept.run);
        hello["agent"] = json!(self.agent);
        if socket.say(&hello).is_err() {
            return Ok(End::Again);
        }
        let mut heard = Instant::now();
        let mut ready = false;
        loop {
            let over = self.hear_session(Duration::ZERO);
            if matches!(over, Some(End::Over)) {
                self.kept.take(r#"{"kind":"closed"}"#);
            }
            if ready && self.kept.shown() != shown {
                shown = self.kept.shown();
                let mut frame = shown.clone();
                frame["type"] = json!("state");
                let _ = socket.say(&frame);
            }
            self.give(&mut socket);
            self.watching(out)?;
            if let Some(end) = over {
                socket.close();
                return Ok(end);
            }
            let waits = self.pages.values().any(|one| !one.answered);
            socket.look(if waits { CLOSE } else { QUIET });
            let text = match socket.hear() {
                Ok(Heard::Text(text)) => text,
                Ok(Heard::Nothing) if heard.elapsed() < SILENCE => continue,
                Ok(Heard::Closed(code, _)) => return Ok(ended(code)),
                Ok(Heard::Nothing) | Err(_) => return Ok(End::Again),
            };
            heard = Instant::now();
            match serde_json::from_str::<Frame>(&text) {
                Ok(Frame::Ready) => {
                    ready = true;
                    put(out, &json!({"event": "ready", "status": say("status_on")}))?;
                }
                Ok(frame) if ready => self.hear_page(frame, out)?,
                _ => {} // What a later host may say.
            }
        }
    }

    /// What a page sent: it goes to the session's plugin, or nowhere.
    fn hear_page(&mut self, frame: Frame, out: &mut impl Write) -> io::Result<()> {
        match frame {
            Frame::Ready | Frame::Beat => Ok(()),
            Frame::Read { watch, run, after } => {
                let asked = Asked {
                    run,
                    after,
                    at: Instant::now(),
                    answered: false,
                };
                self.pages.insert(watch, asked);
                Ok(())
            }
            Frame::Prompt { id, body } => {
                let said = serde_json::from_str::<Prompt>(&body).ok();
                let text = said.map(|said| said.text).unwrap_or_default();
                if text.trim().is_empty() || !self.kept.prompt(&id) {
                    return Ok(());
                }
                if text.chars().count() > PROMPT {
                    let refused = json!({"kind": "refused", "id": id, "why": "long"});
                    self.kept.take(&refused.to_string());
                    return Ok(());
                }
                put(out, &json!({"do": "prompt", "id": id, "text": text}))
            }
            Frame::Stop => put(out, &json!({"do": "stop"})),
            Frame::Answer { body } => {
                let Ok(given) = serde_json::from_str::<Answer>(&body) else {
                    return Ok(());
                };
                let Some(question) = self.kept.answer(&given.ask, given.allow) else {
                    return Ok(());
                };
                let message = say(if question { "unanswered" } else { "refused" });
                put(
                    out,
                    &json!({"do": "answer", "id": given.ask, "allow": given.allow,
                        "answers": given.answers, "message": message}),
                )
            }
        }
    }

    /// Give every page that waits what is new for it, or tell it that nothing is.
    fn give(&mut self, socket: &mut Socket) {
        for (watch, asked) in &mut self.pages {
            if asked.answered {
                continue;
            }
            let new = self.kept.after(asked.run.as_deref(), asked.after);
            let late = || (asked.at.elapsed() > PATIENCE).then(|| self.kept.nothing());
            let Some(Given {
                first,
                after,
                events,
            }) = new.or_else(late)
            else {
                continue;
            };
            asked.answered = true;
            asked.at = Instant::now();
            // A connection that cannot take it is found dead at the next look.
            let _ = socket.say(
                &json!({"type": "events", "watch": watch, "run": self.kept.run,
                "first": first, "after": after, "events": events}),
            );
        }
    }
}

fn ended(code: u16) -> End {
    match code {
        4401 | 4403 => End::Stopped(say("off_there")),
        4409 => End::Elsewhere,
        _ => End::Again,
    }
}
