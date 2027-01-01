//! Beside the window of Vibe or Antigravity: the page hears what the hooks say and what
//! stands on the screen, and what the person sends from there is typed for them. Nothing
//! is typed blind. Every key needs a screen that neosian knows, right before it.

mod calls;
mod keys;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::looks::{Foot, Kind};
use super::news::{self, News, Said};
use super::screen::{Dialog, Picture};
use super::words::Words;
use crate::chat::crypto::random;
use crate::control::kept::hex;
use crate::control::session::{Order, Session};
use crate::control::words::command;
use calls::Call;

/// Times, shorter in tests.
#[derive(Clone, Copy)]
pub struct Times {
    /// Between two looks.
    pub look: Duration,
    /// The person has pressed no key for so long before neosian types a prompt.
    pub quiet: Duration,
    /// How long the program may take to draw what it got.
    pub draws: Duration,
    /// How long its hook may take to say that it began with a prompt.
    pub begins: Duration,
    /// So long it does nothing before its turn counts as stopped, which no hook tells.
    pub still: Duration,
    /// Between two presses of Escape.
    pub again: Duration,
    /// A dialog stands for so long before its key is pressed: right after it opens a
    /// program takes none, so that nobody confirms what they have not read.
    pub stands: Duration,
    /// Since the person's last key, before neosian presses one.
    pub apart: Duration,
}

pub const TIMES: Times = Times {
    look: Duration::from_millis(80),
    quiet: Duration::from_secs(3),
    draws: Duration::from_secs(3),
    begins: Duration::from_secs(10),
    still: Duration::from_secs(2),
    again: Duration::from_millis(1_500),
    stands: Duration::from_secs(1),
    apart: Duration::from_millis(500),
};
/// So often it is asked to stop at most.
const PRESSES: u8 = 3;
const ESCAPE: char = '\x1b';
const ENTER: char = '\r';
/// Takes away the line that is written, or the break before it.
const CLEAR: char = '\x15';

/// The terminal that neosian holds.
pub trait Glass {
    fn picture(&self) -> Picture;
    /// How long ago the person pressed a key. None, if they never did.
    fn quiet(&self) -> Option<Duration>;
    /// Keep what the person types, and give it to the program after.
    fn hold(&self);
    fn let_go(&self);
    fn write(&self, bytes: &[u8]) -> io::Result<()>;
}

/// While it lives the keys are neosian's.
struct Held<'a, Window: Glass>(&'a Window);

impl<'a, Window: Glass> Held<'a, Window> {
    fn new(window: &'a Window) -> Self {
        window.hold();
        Self(window)
    }

    /// What is on the screen once it shows what the person pressed right before.
    fn foot(&self, kind: Kind, times: Times) -> Foot {
        std::thread::sleep(times.look);
        kind.foot(&self.0.picture())
    }

    fn press(&self, key: char) -> bool {
        self.0.write(key.to_string().as_bytes()).is_ok()
    }
}

impl<Window: Glass> Drop for Held<'_, Window> {
    fn drop(&mut self) {
        self.0.let_go();
    }
}

/// A dialog on the screen, as the page has it.
struct Asked {
    id: String,
    dialog: Dialog,
    /// The call it is about, if one fits.
    call: Option<String>,
    since: Instant,
    /// The page's answer, and the same once its key was pressed.
    wanted: Option<bool>,
    given: Option<bool>,
    /// If it still stands then, the answer did not count and the page is asked anew.
    anew: Option<Instant>,
    /// Since when the program is past it.
    over: Option<Instant>,
}

/// A prompt of the page, and since when it is on its way.
struct Sent {
    id: String,
    text: String,
    at: Instant,
}

struct Stop {
    pressed: Option<Instant>,
    presses: u8,
}

/// Opens the way to the page for a session of this name.
type Opens = Box<dyn Fn(&str) -> Session + Send>;

pub struct Side<Window> {
    kind: Kind,
    window: Window,
    hooks: Receiver<Value>,
    open: Opens,
    /// The user's own folder, where Antigravity keeps its conversations.
    user: PathBuf,
    folder: PathBuf,
    times: Times,
    session: Session,
    /// The program's name for the session that it shows.
    native: Option<String>,
    working: bool,
    /// The last prompt it began with, and whether it left something running then.
    prompt: String,
    left: bool,
    calls: Vec<Call>,
    asked: Option<Asked>,
    /// What the last look saw: a dialog counts once it stands still.
    seen: Foot,
    /// The one that is to be typed, and the one that was.
    next: Option<Sent>,
    sent: Option<Sent>,
    /// One that was typed and did not show in time.
    late: Option<String>,
    stop: Option<Stop>,
    still: Option<Instant>,
    words: Option<Words>,
    /// Counts the parts of the answers.
    parts: u64,
}

/// Only what is text: a control character could press keys of its own.
fn clean(text: &str) -> String {
    // A field shows a tab as spaces, so it gets them.
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.replace('\t', "    ");
    let text: String = text
        .chars()
        .filter(|one| *one == '\n' || !one.is_control())
        .collect();
    // What nobody sees at the beginning could hide from them what follows.
    let unseen = |one: char| {
        one.is_whitespace()
            || matches!(one, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202f}'
                | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let text = text.trim_start_matches(unseen).trim_end();
    let mut typed = String::with_capacity(text.len() + 2);
    // A path at the beginning is not a command of the program.
    if text.starts_with('/') {
        typed.push(' ');
    }
    typed.push_str(text);
    // Behind a name of a file a list may open, which would take the Enter.
    if text
        .split_whitespace()
        .last()
        .is_some_and(|last| last.contains('@'))
    {
        typed.push(' ');
    }
    typed
}

fn same(one: &str, other: &str) -> bool {
    let bare = |text: &str| -> String { text.split_whitespace().collect() };
    bare(one) == bare(other)
}

impl<Window: Glass> Side<Window> {
    pub fn new(
        kind: Kind,
        window: Window,
        hooks: Receiver<Value>,
        (user, folder): (&Path, &Path),
        open: Opens,
    ) -> Self {
        // Antigravity names its session only with the first prompt, and the person may
        // want to write that one on the page.
        let name = hex(&random::<16>());
        Self {
            session: open(&name),
            kind,
            window,
            hooks,
            open,
            user: user.into(),
            folder: folder.into(),
            times: TIMES,
            native: None,
            working: false,
            prompt: String::new(),
            left: false,
            calls: vec![],
            asked: None,
            seen: Foot::Unknown,
            next: None,
            sent: None,
            late: None,
            stop: None,
            still: None,
            words: None,
            parts: 0,
        }
    }

    /// Until the program is over.
    pub fn run(&mut self, over: &AtomicBool) {
        while !over.load(Ordering::Relaxed) {
            self.step();
            std::thread::sleep(self.times.look);
        }
        // What its last hooks said.
        self.hear();
        self.session.close();
    }

    pub fn step(&mut self) {
        self.hear();
        for order in self.session.orders() {
            self.carry_out(order);
        }
        self.look();
    }

    fn hear(&mut self) {
        let all: Vec<Value> = self.hooks.try_iter().collect();
        for one in &all {
            if let Some(said) = news::read(self.kind, one) {
                self.take(said);
            }
        }
        if self.working {
            self.answers();
        }
    }

    /// What Antigravity said since, from its own file.
    fn answers(&mut self) {
        let found = self.words.as_mut().map_or(vec![], Words::new_ones);
        for (step, words) in found {
            self.session.text(&format!("step {step}"), &words);
        }
        self.session.flush();
    }

    /// The program shows another session, or says for the first time which one.
    fn shows(&mut self, said: &Said) {
        if said.session.is_empty() || self.native.as_deref() == Some(&said.session) {
            return;
        }
        if self.native.is_some() {
            self.session.close();
            self.session = (self.open)(&said.session);
            self.working = false;
            self.calls.clear();
            self.asked = None;
            self.stop = None;
        }
        self.session.is(&said.session);
        self.words = Words::of(&self.user, &said.session, &said.transcript);
        self.native = Some(said.session.clone());
    }

    fn take(&mut self, said: Said) {
        if said.child {
            // Its tools ask in this window too. The rest is its own.
            for one in said.news {
                match one {
                    News::Tool { id, name, input } => self.calls(id, &name, &input),
                    News::Done { id, .. } => self.calls.retain(|call| call.id != id),
                    _ => {}
                }
            }
            return;
        }
        if said.over {
            // Another session may follow in the same window, and says so itself.
            self.ends(false, None);
            return;
        }
        self.shows(&said);
        // What is written from there on belongs to the turn that begins now, and comes
        // after its prompt.
        match (&mut self.words, said.steps) {
            (Some(words), Some(steps)) => words.begins(steps),
            _ => self.answers(),
        }
        for one in said.news {
            self.news(one);
        }
    }

    fn calls(&mut self, id: String, name: &str, input: &Value) {
        self.calls.retain(|call| call.id != id);
        self.calls.push(Call::new(id, name, input, &self.folder));
    }

    fn news(&mut self, one: News) {
        match one {
            News::Model(name) => self.session.model(&name),
            News::Prompt { text, person } => {
                self.working = true;
                self.still = None;
                self.late = None;
                self.session.begin();
                let ours = self.sent.take_if(|sent| same(&sent.text, &text));
                // What agy left running brings it back, and it names the same prompt again.
                let back = std::mem::take(&mut self.left) && self.prompt == text;
                self.prompt.clone_from(&text);
                if back && ours.is_none() {
                    return;
                }
                let id = ours.as_ref().map(|sent| &*sent.id);
                let from = if person { "terminal" } else { "other" };
                self.session.said(id, &text, from);
            }
            News::Words(words) => {
                self.parts += 1;
                let step = format!("part {}", self.parts);
                self.session.text(&step, words.trim());
                self.session.flush();
            }
            News::Tool { id, name, input } => {
                self.calls(id.clone(), &name, &input);
                if let Some(call) = self.calls.last() {
                    self.session.tool(&id, &call.ask.tool, &call.ask.detail);
                }
            }
            News::Done { id, ok, output } => {
                self.calls.retain(|call| call.id != id);
                let asked = self.asked.as_ref().and_then(|asked| asked.call.as_ref());
                if asked == Some(&id) {
                    self.is_answered();
                }
                self.session.done(&id, ok, &output);
            }
            News::End { failed, left } => {
                self.ends(false, failed.as_deref());
                self.left = left;
            }
        }
    }

    /// The program went on, and its dialog may stand a moment longer on the screen.
    fn is_answered(&mut self) {
        if let Some(asked) = &mut self.asked {
            let given = asked.given.map(|allow| (allow, None));
            self.session.answered(&asked.id, given);
            asked.over.get_or_insert_with(Instant::now);
        }
    }

    fn ends(&mut self, stopped: bool, failed: Option<&str>) {
        self.answers();
        self.is_answered();
        self.working = false;
        self.still = None;
        self.stop = None;
        self.calls.clear();
        self.session.end(stopped, failed, None);
    }

    fn carry_out(&mut self, order: Order) {
        match order {
            Order::Prompt(prompt) => {
                // Here they would do something else than in a conversation: a program's
                // command opens its own views, and behind `!` stands one for the shell.
                let text = clean(&prompt.text);
                let why = if text.starts_with('!') {
                    Some("shell")
                } else {
                    command(text.trim_start()).map(|_| "terminal")
                };
                if let Some(why) = why {
                    return self.session.refuse(&prompt.id, why);
                }
                if let Some(before) = self.next.take() {
                    self.session.refuse(&before.id, "field");
                }
                self.next = Some(Sent {
                    id: prompt.id,
                    text,
                    at: Instant::now(),
                });
            }
            Order::Stop => {
                if self.working {
                    self.stop.get_or_insert(Stop {
                        pressed: None,
                        presses: 0,
                    });
                }
            }
            Order::Answer { id, allow, .. } => self.answer(&id, allow),
        }
    }
}

#[cfg(test)]
mod tests;
