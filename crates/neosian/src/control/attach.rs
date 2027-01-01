//! `neosian remote attach`: beside one open session, started by the session's
//! own plugin and ended with it. The plugin says what the session does on
//! standard input, and reads what the person sent on standard output; there is
//! no other way in. The connection goes to the host the machine is signed in to, and
//! stays while remote control is off, so that the person can turn it on from anywhere.
//! The host passes things on; who wrote them is checked here.
//! For an agent that neosian starts itself, `beside` does the same in a thread.

use std::collections::{BTreeMap, VecDeque};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError, channel};
use std::time::{Duration, Instant};

use clap::Args;
use serde::Deserialize;
use serde_json::{Value, json};

use super::kept::{Kept, hex};
use super::signed::{Place, Signed, Yes};
use super::signed_in;
use super::switch::{self, Switch};
use super::words::{say, why};
use crate::chat::crypto::{random, sha256};
use crate::chat::session::{by_now, is_name};
use crate::chat::socket::{Heard, Refusal, Socket};

mod keys;
mod page;
mod queue;
use keys::Keys;
use page::{Command, See};
use queue::Waiting;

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
/// While there is a picture to give.
const BUSY: Duration = Duration::from_millis(1);
/// A page that shows the list says so every 20 seconds. One that does not is closed.
const LISTED: Duration = Duration::from_secs(45);
/// How often a new step is told. The page asks for the list every three seconds.
const STEPS: Duration = Duration::from_secs(2);
/// How soon it is seen that remote control was turned on or off here.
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
    /// The person used the switch in the web app.
    On(Yes),
    Off,
    Read {
        watch: String,
        run: Option<String>,
        after: u64,
        #[serde(flatten)]
        signed: Signed,
    },
    /// A page shows the list of the person's agents.
    Look(Signed),
    /// A page wants to see a picture that an event named.
    See(See),
    Prompt(Command),
    /// One of the prompts that wait goes into the work that runs, or is taken back.
    Now(Command),
    Back(Command),
    Answer(Command),
    Stop(Command),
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
    folder: &'a Path,
    /// The session as the host names it: a hash, so that its own ID stays here.
    name: String,
    lines: Receiver<String>,
    kept: Kept,
    keys: Option<Keys>,
    pages: BTreeMap<String, Asked>,
    /// The pictures that pages wait for, and what is still to be sent of the first.
    wanted: VecDeque<See>,
    parts: VecDeque<Value>,
    /// Prompts that the agent has not got.
    waiting: VecDeque<Waiting>,
    /// Prompts that go nowhere, until a page can hear it.
    gone: Vec<String>,
    watched: usize,
    looked: Instant,
    switch: Switch,
    /// Which stand of the switch this connection has said, and whether the host
    /// passes things on since.
    said: Option<String>,
    ready: bool,
    shown: Value,
    /// When a page last showed the list, what it was told that the agent does, and when.
    listed: Option<Instant>,
    doing: Option<String>,
    told: Instant,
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
    let id = (&*args.agent, &*args.session, true);
    beside(home, id, &here, lines(), out)
}

/// Be beside the open session `id` of `agent` until `lines`, what it does, end. If the
/// agent's own name for it is not known yet, `id` is another one.
pub fn beside(
    home: &Path,
    (agent, id, native): (&str, &str, bool),
    folder: &Path,
    lines: Receiver<String>,
    out: &mut impl Write,
) -> io::Result<u8> {
    let Some(switch) = switch::read(home) else {
        return stop(out, &say("needs_on"));
    };
    let known = native && crate::chat::machine::opened(home);
    let session = known.then(|| crate::chat::session::id(home, agent, id, folder, true));
    let short = folder.file_name().unwrap_or(folder.as_os_str());
    let short: String = short.to_string_lossy().chars().take(200).collect();
    let name = sha256(format!("{agent}\0{id}").as_bytes());
    super::given::tidy(home);
    let mut kept = Kept::new(&short);
    kept.session = session.filter(|name| is_name(name));
    kept.looked.off = !switch.on;
    Attached {
        home,
        agent,
        folder,
        name: hex(&name[..16]),
        lines,
        kept,
        keys: None,
        pages: BTreeMap::new(),
        wanted: VecDeque::new(),
        parts: VecDeque::new(),
        waiting: VecDeque::new(),
        gone: vec![],
        watched: 0,
        looked: Instant::now(),
        switch,
        said: None,
        ready: false,
        shown: Value::Null,
        listed: None,
        doing: None,
        told: Instant::now(),
    }
    .run(out)
}

/// The plugin is told that nothing starts this again but the person.
fn stop(out: &mut impl Write, reason: &str) -> io::Result<u8> {
    put(out, &json!({"event": "stopped", "reason": reason})).map(|()| 1)
}

impl Attached<'_> {
    fn run(&mut self, out: &mut impl Write) -> io::Result<u8> {
        let mut pause = SHORTEST;
        let mut taken: Option<Instant> = None;
        loop {
            let began = Instant::now();
            match self.connected(out)? {
                End::Over => return Ok(0),
                End::Stopped(reason) => return stop(out, &reason),
                // Once can be this session's connection from before a stall.
                // Twice in a row is another process with this session.
                End::Elsewhere if taken.is_some_and(|at| at.elapsed() < 2 * STEADY) => {
                    return stop(out, &say("elsewhere"));
                }
                End::Elsewhere => taken = Some(Instant::now()),
                End::Again => {}
            }
            self.nobody();
            self.watching(out)?;
            if began.elapsed() > STEADY {
                pause = SHORTEST;
            }
            let spread = u32::from(random::<1>()[0]) + 256;
            let until = Instant::now() + pause * spread / 512;
            while Instant::now() < until {
                if let Some(end) = self.hear_session(Duration::from_millis(100)) {
                    return match end {
                        End::Stopped(reason) => stop(out, &reason),
                        _ => Ok(0),
                    };
                }
                self.hand_on(out)?;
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
        self.is_named();
        if self.looked.elapsed() < SWITCH {
            return None;
        }
        self.look()
    }

    /// The agent told its own name for the session, and its start hook gives it ours.
    fn is_named(&mut self) {
        let Some((id, since)) = &self.kept.native else {
            return;
        };
        if crate::chat::machine::opened(self.home) {
            let since = Some(*since);
            let found = by_now(self.home, self.agent, id, self.folder, since);
            let Some(name) = found else { return };
            self.kept.session = Some(name).filter(|name| is_name(name));
        }
        self.kept.native = None;
    }

    /// No page follows any more, or none that counts.
    fn nobody(&mut self) {
        self.pages.clear();
        self.wanted.clear();
        self.parts.clear();
    }

    /// Look at this computer's switch. While it is off no page follows, and what a page
    /// signed before does not count once it is on again.
    fn look(&mut self) -> Option<End> {
        self.looked = Instant::now();
        let Some(now) = switch::read(self.home) else {
            self.ready = false;
            self.nobody();
            self.let_go_of_waiting();
            return Some(End::Stopped(say("needs_on")));
        };
        if now.number != self.switch.number {
            self.ready = false;
            self.nobody();
            self.kept.begin_again();
            self.kept.looked.off = !now.on;
            if !now.on {
                self.kept.looked.forget();
            }
            self.switch = now;
            self.let_go_of_waiting();
        }
        None
    }

    /// Tell the host how the switch stands, and while it is on what the list shows.
    fn say_how_it_stands(
        &mut self,
        place: &Place,
        socket: &mut Socket,
        out: &mut impl Write,
    ) -> io::Result<()> {
        self.said = Some(self.switch.number.clone());
        let mut here = self.switch.said();
        here["type"] = json!("here");
        here["session"] = json!(self.name);
        let _ = socket.say(&here);
        if !self.switch.on {
            self.watched = 0;
            return put(out, &json!({"event": "off", "status": null}));
        }
        (self.shown, self.doing) = (self.kept.shown(), None);
        let Some(mut hello) = self.sealed(place, "hello") else {
            return Ok(());
        };
        hello["run"] = json!(self.kept.run);
        hello["agent"] = json!(self.agent);
        // A connection that cannot take it is found dead at the next look.
        let _ = socket.say(&hello);
        Ok(())
    }

    /// The list hears at once how the agent stands. What it does leaves this computer only while
    /// a page shows the list, and as that changes many times a second, only every now and then.
    fn say_what_changed(&mut self, place: &Place, socket: &mut Socket) {
        if !self.ready {
            return;
        }
        let listed = self.listed.is_some_and(|at| at.elapsed() < LISTED);
        let doing = self.kept.doing().filter(|_| listed);
        let shown = self.kept.shown();
        let moved = doing != self.doing.as_deref() && self.told.elapsed() >= STEPS;
        if shown == self.shown && !moved {
            return;
        }
        (self.doing, self.told) = (doing.map(str::to_owned), Instant::now());
        self.shown = shown;
        if let Some(frame) = self.sealed(place, "state") {
            let _ = socket.say(&frame);
        }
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
        if let Some(end) = self.needs_keys() {
            return Ok(end);
        }
        let address = format!("{}/attach", signed.host.endpoint);
        let mut socket = match Socket::connect(&address, &signed.host.token, FRAME) {
            Ok(socket) => socket,
            Err(Refusal::Status(401 | 403)) => return Ok(End::Stopped(say("off_there"))),
            Err(Refusal::Status(404)) => return Ok(End::Stopped(say("needs_host"))),
            Err(_) => return Ok(End::Again),
        };
        let Some(place) = Place::of(&signed.state) else {
            return Ok(End::Stopped(say("needs_on")));
        };
        (self.said, self.ready, self.listed) = (None, false, None);
        let mut heard = Instant::now();
        loop {
            let over = self.hear_session(Duration::ZERO);
            if matches!(over, Some(End::Over)) {
                self.kept.take(r#"{"kind":"closed"}"#);
            }
            if self.said.as_ref() != Some(&self.switch.number) {
                self.say_how_it_stands(&place, &mut socket, out)?;
            }
            self.look_at_keys();
            self.say_what_changed(&place, &mut socket);
            self.hand_on(out)?;
            self.give(&place, &mut socket);
            self.show(&place, &mut socket);
            if self.ready {
                self.watching(out)?;
            }
            if let Some(end) = over {
                socket.close();
                return Ok(end);
            }
            let waits = self.pages.values().any(|one| !one.answered) || self.has_waiting();
            let busy = !self.wanted.is_empty() || !self.parts.is_empty();
            socket.look(match (busy, waits) {
                (true, _) => BUSY,
                (_, true) => CLOSE,
                _ => QUIET,
            });
            let text = match socket.hear() {
                Ok(Heard::Text(text)) => text,
                Ok(Heard::Nothing) if heard.elapsed() < SILENCE => continue,
                Ok(Heard::Closed(code, _)) => return Ok(ended(code)),
                Ok(Heard::Nothing) | Err(_) => return Ok(End::Again),
            };
            heard = Instant::now();
            match serde_json::from_str::<Frame>(&text) {
                Ok(Frame::Ready) if self.switch.on => {
                    (self.ready, self.doing) = (true, None);
                    put(out, &json!({"event": "ready", "status": say("status_on")}))?;
                }
                Ok(Frame::On(yes)) => {
                    let _ = switch::turned_on(self.home, &place, &yes);
                    self.look();
                }
                Ok(Frame::Off) => {
                    let _ = switch::turned_off(self.home);
                    self.look();
                }
                Ok(frame) if self.ready => self.hear_page(&place, frame, out)?,
                _ => {} // What a later host may say.
            }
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
