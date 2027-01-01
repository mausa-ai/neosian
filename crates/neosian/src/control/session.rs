//! An open session of an agent that neosian started itself, because its own
//! extensions cannot be told what to do from outside. The connection to the
//! page is `attach`'s, in a thread of its own; the turn, the question and every
//! permission stay the agent's. The same as `assets/clients/remote/attached.js`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};

use super::attach;

/// How often what the agent says is passed on.
const PIECE: Duration = Duration::from_millis(250);
/// How long the page may take to hear that a session is closed.
const CLOSING: Duration = Duration::from_secs(2);

#[derive(Debug, Deserialize, PartialEq)]
pub struct Prompt {
    pub id: String,
    pub text: String,
    /// Where the pictures are that came with it. The text names every file.
    #[serde(default)]
    pub pictures: Vec<String>,
    /// It goes into the work that runs.
    #[serde(default)]
    pub now: bool,
}

/// What the person sent from their page.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Order {
    Prompt(Prompt),
    Stop,
    Answer {
        id: String,
        allow: bool,
        #[serde(default)]
        answers: Option<BTreeMap<String, String>>,
        #[serde(default)]
        message: String,
    },
}

/// A question of the agent, with everything that decides.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    pub tool: String,
    pub detail: String,
    pub before: Option<String>,
    pub change: Option<String>,
    /// Every other setting of the call.
    pub more: String,
    pub why: String,
    pub plan: bool,
    /// A yes holds until the turn is over: the agent takes no shorter one.
    pub turn: bool,
    /// Something of it is not known here, so the page may only refuse it.
    pub part: bool,
    /// What it wants to know, instead of what it wants to do.
    pub questions: Option<Value>,
}

/// A file of the project by its name there; any other by its whole path.
pub fn named(path: &str, folder: &Path) -> String {
    let inside = Path::new(path).strip_prefix(folder).ok();
    let inside = inside.filter(|one| !one.as_os_str().is_empty() && !path.contains("/../"));
    inside.map_or_else(|| path.to_owned(), |one| one.to_string_lossy().into_owned())
}

/// Those that say something, in one line.
pub fn joined(parts: impl IntoIterator<Item = Option<String>>) -> String {
    let parts = parts.into_iter().flatten().filter(|part| !part.is_empty());
    parts.collect::<Vec<_>>().join(", ")
}

pub struct Session {
    tell: Option<Sender<String>>,
    told: Receiver<String>,
    /// The page's prompts that the agent has not begun.
    later: Vec<String>,
    asks: BTreeSet<String>,
    working: bool,
    model: String,
    step: String,
    words: String,
    since: Instant,
    /// Whether the agent can be given a prompt, where neosian types it.
    free: Option<bool>,
    /// Remote control is off, or this has no way to the page: nothing comes for now.
    pub stopped: bool,
}

/// Gives each line that `attach` writes to the session.
struct Lines(Sender<String>, Vec<u8>);

impl Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.1.extend_from_slice(bytes);
        while let Some(end) = self.1.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.1.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line).into_owned();
            self.0.send(line).map_err(|_| io::ErrorKind::BrokenPipe)?;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Session {
    /// The page's way to the session that the agent calls `id`.
    pub fn open(home: &Path, agent: &'static str, id: &str, folder: &Path) -> Self {
        Self::start(home, (agent, id, true), folder)
    }

    /// The same before the agent told its own name for the session, which `is` does then.
    pub fn unnamed(home: &Path, agent: &'static str, id: &str, folder: &Path) -> Self {
        Self::start(home, (agent, id, false), folder)
    }

    fn start(home: &Path, id: (&'static str, &str, bool), folder: &Path) -> Self {
        let (agent, id, native) = id;
        let (tell, lines) = channel();
        let (say, told) = channel();
        let (home, id): (PathBuf, String) = (home.into(), id.into());
        let folder = folder.to_path_buf();
        std::thread::spawn(move || {
            let mut out = Lines(say, vec![]);
            attach::beside(&home, (agent, &id, native), &folder, lines, &mut out)
        });
        Self::with(tell, told)
    }

    fn with(tell: Sender<String>, told: Receiver<String>) -> Self {
        Self {
            tell: Some(tell),
            told,
            later: vec![],
            asks: BTreeSet::new(),
            working: false,
            model: String::new(),
            step: String::new(),
            words: String::new(),
            since: Instant::now(),
            free: None,
            stopped: false,
        }
    }

    fn tell(&self, event: &Value) {
        if let Some(tell) = &self.tell {
            let _ = tell.send(event.to_string());
        }
    }

    /// Whether its field is free for a prompt. An agent that this is never told of can be
    /// given one at any time; one that it is told of takes none into its work.
    pub fn free(&mut self, free: bool) {
        if self.free != Some(free) {
            self.free = Some(free);
            self.tell(&json!({"kind": "field", "free": free}));
        }
    }

    /// Under which name the agent knows this session, if that was not known at first.
    pub fn is(&self, id: &str) {
        self.tell(&json!({"kind": "native", "id": id}));
    }

    /// What was said and done before, the oldest first. Nothing else is told before it.
    pub fn before(&self, all: &[Value]) {
        if !all.is_empty() {
            self.tell(&json!({"kind": "before", "all": all}));
        }
    }

    /// What the person sent since the last look. A prompt is on the page from
    /// here on, and waits until the agent begins it or it is refused.
    pub fn orders(&mut self) -> Vec<Order> {
        if self.since.elapsed() >= PIECE {
            self.flush();
        }
        let lines: Vec<String> = self.told.try_iter().collect();
        let mut orders = vec![];
        for line in &lines {
            let Ok(order) = serde_json::from_str(line) else {
                let news: Value = serde_json::from_str(line).unwrap_or_default();
                match news["event"].as_str() {
                    Some("off" | "stopped") => self.stopped = true,
                    Some("ready") => self.stopped = false,
                    _ => {}
                }
                continue;
            };
            if let Order::Prompt(Prompt { id, text, .. }) = &order {
                self.tell(
                    &json!({"kind": "said", "id": id, "text": text, "from": "remote",
                    "later": self.waits()}),
                );
                self.later.push(id.clone());
            }
            orders.push(order);
        }
        orders
    }

    /// Whether something comes before the next prompt.
    pub fn waits(&self) -> bool {
        self.working || !self.later.is_empty()
    }

    pub fn begin(&mut self) {
        if !self.working {
            self.tell(&json!({"kind": "start", "begun": null}));
        }
        self.working = true;
    }

    /// The agent read a prompt of the page, or `text` that came `from` elsewhere: the
    /// terminal, or `other` when no person wrote it.
    pub fn said(&mut self, id: Option<&str>, text: &str, from: &str) {
        let place = self.later.iter().position(|one| Some(one.as_str()) == id);
        if let Some(place) = place {
            let begun = self.later.remove(place);
            self.tell(&json!({"kind": "start", "begun": begun}));
        } else if !text.is_empty() {
            self.tell(
                &json!({"kind": "said", "id": null, "text": text, "from": from,
                "later": false}),
            );
        }
    }

    pub fn refuse(&mut self, id: &str, why: &str) {
        self.later.retain(|one| one != id);
        self.tell(&json!({"kind": "refused", "id": id, "why": why}));
    }

    /// The turn is over. A question that outlives it, `kept`, is asked again after.
    pub fn end(&mut self, stopped: bool, failed: Option<&str>, kept: Option<&str>) {
        self.flush();
        if let Some(kept) = kept {
            self.asks.remove(kept);
        }
        for id in std::mem::take(&mut self.asks) {
            self.settled(&id, "elsewhere", None, None);
        }
        if self.working {
            self.tell(&json!({"kind": "end", "stopped": stopped, "failed": failed}));
        }
        self.working = false;
    }

    pub fn model(&mut self, name: &str) {
        if !name.is_empty() && name != self.model {
            name.clone_into(&mut self.model);
            self.tell(&json!({"kind": "model", "model": name}));
        }
    }

    pub fn text(&mut self, step: &str, add: &str) {
        if step != self.step {
            self.flush();
            step.clone_into(&mut self.step);
        }
        if self.words.is_empty() {
            self.since = Instant::now();
        }
        self.words.push_str(add);
    }

    /// Pass on the words that wait for more of them.
    pub fn flush(&mut self) {
        let add = std::mem::take(&mut self.words);
        if !add.is_empty() {
            self.tell(&json!({"kind": "text", "step": self.step, "add": add}));
        }
    }

    pub fn tool(&mut self, id: &str, tool: &str, detail: &str) {
        self.flush();
        self.tell(&json!({"kind": "tool", "id": id, "tool": tool, "detail": detail}));
    }

    /// The step `id` gave the agent a picture: its file, as standard base64.
    pub fn looked(&self, id: &str, data: &str) {
        self.tell(&json!({"kind": "picture", "of": id, "data": data}));
    }

    pub fn done(&self, id: &str, ok: bool, output: &str) {
        self.tell(&json!({"kind": "done", "id": id, "ok": ok, "output": output}));
    }

    pub fn ask(&mut self, id: &str, about: &Ask) {
        if !self.asks.insert(id.into()) {
            return;
        }
        self.put(id, None, about);
    }

    /// The question `old` stands, because its answer did not reach the agent or was not
    /// for all of it. It is a new one, so no answer to the old one counts for it.
    pub fn again(&mut self, old: &str, id: &str, about: &Ask) {
        if self.asks.remove(old) {
            self.asks.insert(id.into());
            self.put(id, Some(old), about);
        }
    }

    fn put(&mut self, id: &str, instead: Option<&str>, about: &Ask) {
        self.flush();
        self.tell(
            &json!({"kind": "ask", "id": id, "instead": instead, "tool": about.tool,
            "detail": about.detail, "before": about.before, "change": about.change,
            "more": about.more, "why": about.why, "plan": about.plan, "turn": about.turn,
            "long": about.part, "questions": about.questions}),
        );
    }

    /// A question has its answer: the page's, or one from elsewhere.
    pub fn answered(&mut self, id: &str, page: Option<(bool, Option<&BTreeMap<String, String>>)>) {
        if !self.asks.remove(id) {
            return;
        }
        match page {
            Some((allow, given)) => self.settled(id, "remote", Some(allow), given),
            None => self.settled(id, "elsewhere", None, None),
        }
    }

    fn settled(
        &self,
        id: &str,
        by: &str,
        allow: Option<bool>,
        given: Option<&BTreeMap<String, String>>,
    ) {
        let answers: Option<Vec<_>> = given.map(|given| given.values().collect());
        self.tell(
            &json!({"kind": "answered", "id": id, "by": by, "allow": allow,
            "answers": answers}),
        );
    }

    /// Tell the page that the session is closed, and wait a moment for it.
    pub fn close(&mut self) {
        self.flush();
        self.tell = None;
        let until = Instant::now() + CLOSING;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            if self.told.recv_timeout(left) == Err(RecvTimeoutError::Disconnected) {
                return;
            }
        }
    }
}

#[cfg(test)]
impl Session {
    /// One without a page: what it would hear, and a way to send it orders.
    pub fn alone() -> (Self, Sender<String>, Receiver<String>) {
        let (tell, heard) = channel();
        let (say, told) = channel();
        (Self::with(tell, told), say, heard)
    }
}
