//! Codex: its terminal and this program are two clients of one `codex
//! app-server`, which neosian started for this terminal alone. Codex tells
//! both what a session does and asks both; the first answer counts.

mod asks;
#[cfg(test)]
mod tests;
mod thread;
mod unix;

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::rpc::{Message, Rpc, Wire};
use super::session::{Order, Prompt, Session};
use super::words::command;
use thread::{Aside, Thread, input, key};
pub use unix::Unix;

/// One look for news, and for sessions that were opened.
const WAIT: Duration = Duration::from_millis(100);
const LOOK: Duration = Duration::from_secs(1);
/// Codex's own commands, which its terminal carries out itself.
const TERMINAL: &str = "agent agents app apps approvals archive btw cd clean clear collab copy \
    debug diff exit experimental fast feedback fork goal hooks ide init keymap logout mcp \
    memories mention model new permissions personality plan plugins ps quit raw realtime rename \
    resume review settings side skills status statusline stop subagents theme title usage vim";

enum Wanted {
    Ready,
    Loaded,
    Read(String),
    Joined(String),
    /// A turn of this thread was wanted, for this prompt of the page.
    Turn(String, Option<String>),
    /// The running turn of this thread was to take this answer.
    Steer(String, String),
    /// The running turn of this thread was to take this prompt of the page.
    Into(String, Prompt),
    Nothing,
}

enum Known {
    /// Codex was asked what it is.
    Asked,
    /// One of Codex's own, or one that the terminal has left.
    Left,
    /// A subagent of the thread: what it asks is the person's too.
    Helper(String),
    Own(Box<Thread>),
}

/// A question that is open, and whose it is.
struct Request {
    id: Value,
    root: String,
    method: String,
    params: Value,
}

type Opened = Box<dyn FnMut(&str, &Path) -> Session + Send>;

pub struct Side<Line> {
    rpc: Rpc<Line, Wanted>,
    known: BTreeMap<String, Known>,
    requests: BTreeMap<String, Request>,
    /// The changes of a file item, and whose it is: a question names only the item.
    changes: HashMap<String, (String, Value)>,
    open: Opened,
    /// Unix seconds: a turn from before this is not told as news.
    since: i64,
    looked: Option<Instant>,
}

fn now() -> i64 {
    let since = std::time::SystemTime::UNIX_EPOCH.elapsed();
    since.map_or(0, |since| since.as_secs().try_into().unwrap_or(0))
}

fn word<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}

impl<Line: Wire> Side<Line> {
    pub fn new(line: Line, open: Opened) -> Self {
        Self {
            rpc: Rpc::new(line),
            known: BTreeMap::new(),
            requests: BTreeMap::new(),
            changes: HashMap::new(),
            open,
            since: now(),
            looked: None,
        }
    }

    /// Follow every session of the terminal until it is over.
    pub fn run(&mut self, over: &AtomicBool) -> io::Result<()> {
        let name = json!({"name": "neosian-remote", "version": env!("CARGO_PKG_VERSION")});
        let hello = json!({"clientInfo": name, "capabilities": {"experimentalApi": true}});
        let mut result = self.rpc.call("initialize", &hello, Wanted::Ready);
        while result.is_ok() && !over.load(Ordering::Relaxed) {
            result = self.step();
        }
        for known in self.known.values_mut() {
            if let Known::Own(thread) = known {
                thread.session.close();
            }
        }
        result
    }

    fn step(&mut self) -> io::Result<()> {
        if let Some(message) = self.rpc.next(WAIT)? {
            self.hear(message)?;
        }
        let own: Vec<String> = self.own().cloned().collect();
        for id in own {
            for order in self.thread(&id).map_or(vec![], |one| one.session.orders()) {
                self.carry_out(&id, order)?;
            }
            // What still waited here was sent while it was on.
            if let Some(thread) = self.thread(&id).filter(|one| one.session.stopped) {
                thread.later.clear();
            }
        }
        if self.looked.is_some_and(|at| at.elapsed() >= LOOK) {
            self.looked = Some(Instant::now());
            self.rpc
                .call("thread/loaded/list", &json!({}), Wanted::Loaded)?;
        }
        Ok(())
    }

    fn own(&self) -> impl Iterator<Item = &String> {
        let own = |(id, known): (_, &Known)| matches!(known, Known::Own(_)).then_some(id);
        self.known.iter().filter_map(own)
    }

    fn thread(&mut self, id: &str) -> Option<&mut Thread> {
        match self.known.get_mut(id) {
            Some(Known::Own(thread)) => Some(thread),
            _ => None,
        }
    }

    fn hear(&mut self, message: Message<Wanted>) -> io::Result<()> {
        match message {
            Message::Answer(Wanted::Ready, answer) => {
                answer.map_err(io::Error::other)?;
                self.looked = Some(Instant::now() - LOOK);
                self.rpc.tell("initialized")
            }
            Message::Answer(Wanted::Loaded, Ok(found)) => self.loaded(&found["data"]),
            Message::Answer(Wanted::Read(id), found) => {
                self.found(id, &found.unwrap_or_default()["thread"]);
                Ok(())
            }
            Message::Answer(Wanted::Joined(id), found) => {
                let since = self.since;
                let turns = found.as_ref().ok();
                let turns = turns.and_then(|found| found["thread"]["turns"].as_array());
                let items = turns.and_then(|turns| turns.last()?["items"].as_array());
                for one in items.into_iter().flatten() {
                    self.changes(&id, one);
                }
                if let (Ok(found), Some(thread)) = (found, self.thread(&id)) {
                    thread.join(&found, since);
                }
                self.next(&id)
            }
            Message::Answer(Wanted::Turn(id, prompt), answer) => self.turned(&id, prompt, answer),
            // That turn was over already.
            Message::Answer(Wanted::Steer(id, text), Err(_)) => {
                self.start(&id, None, (&text, &[]), None)
            }
            // Or it is one that takes nothing, such as a review: then it waits after all.
            Message::Answer(Wanted::Into(id, prompt), Err(_)) => {
                if let Some(thread) = self.thread(&id) {
                    thread.later.push_front(prompt);
                }
                self.next(&id)
            }
            Message::Answer(..) => Ok(()),
            Message::Said(Some(id), method, params) => {
                self.asked(id, method, params);
                Ok(())
            }
            Message::Said(None, method, params) => self.told(&method, &params),
        }
    }

    fn loaded(&mut self, all: &Value) -> io::Result<()> {
        let all: Vec<&str> = all
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        self.known.retain(|id, known| {
            let here = all.contains(&id.as_str());
            if let (false, Known::Own(thread)) = (here, known) {
                thread.session.close();
            }
            here
        });
        for id in all {
            match self.known.get(id) {
                None => {
                    self.known.insert(id.into(), Known::Asked);
                    let about = json!({"threadId": id, "includeTurns": false});
                    self.rpc
                        .call("thread/read", &about, Wanted::Read(id.into()))?;
                }
                // A new one can be joined from its first turn.
                Some(Known::Own(thread)) if !thread.joined => self.join(id)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn join(&mut self, id: &str) -> io::Result<()> {
        let about = json!({"threadId": id});
        self.rpc
            .call("thread/resume", &about, Wanted::Joined(id.into()))
    }

    /// What a thread is: the terminal's, a subagent's, or one that Codex keeps for
    /// itself, for titles and the like.
    fn found(&mut self, id: String, about: &Value) {
        let parent = about["parentThreadId"].as_str();
        let known = if about.is_null() {
            self.known.remove(&id); // It is asked again at the next look.
            return;
        } else if let Some(parent) = parent {
            match self.known.get(parent) {
                Some(Known::Own(_)) => Known::Helper(parent.into()),
                Some(Known::Helper(root)) => Known::Helper(root.clone()),
                _ => Known::Left,
            }
        } else if about["ephemeral"] == true || about["source"].is_object() {
            Known::Left
        } else {
            let folder = PathBuf::from(word(about, "cwd"));
            let session = (self.open)(&id, &folder);
            Known::Own(Box::new(Thread::new(session, folder)))
        };
        let (own, helper) = (
            matches!(known, Known::Own(_)),
            matches!(known, Known::Helper(_)),
        );
        self.known.insert(id.clone(), known);
        if own {
            self.leave_others(&id);
        }
        if own || helper {
            let _ = self.join(&id);
        }
    }

    /// The terminal shows one session at a time. One that it has left goes from the
    /// page as well, once its work is done.
    fn leave_others(&mut self, newest: &str) {
        let others: Vec<String> = self.own().filter(|id| *id != newest).cloned().collect();
        for id in others {
            if let Some(thread) = self.thread(&id) {
                thread.left = true;
            }
            self.let_go(&id);
        }
    }

    fn let_go(&mut self, id: &str) {
        let Some(thread) = self.thread(id).filter(|one| one.left && !one.is_busy()) else {
            return;
        };
        thread.session.close();
        self.known.insert(id.into(), Known::Left);
        let about = json!({"threadId": id});
        let _ = self.rpc.call("thread/unsubscribe", &about, Wanted::Nothing);
    }

    fn turned(
        &mut self,
        id: &str,
        prompt: Option<String>,
        answer: Result<Value, String>,
    ) -> io::Result<()> {
        let Some(thread) = self.thread(id) else {
            return Ok(());
        };
        thread.starting = false;
        match answer {
            Ok(found) => {
                // Codex may have told of it already, and even that it is over.
                let turn = found["turn"]["id"].as_str();
                if let Some(turn) = turn.filter(|turn| !thread.knows(turn)) {
                    thread.turn = Some(turn.into());
                }
                if thread.joined {
                    return Ok(());
                }
                self.join(id)
            }
            Err(why) => {
                if let Some(prompt) = prompt {
                    thread.session.refuse(&prompt, &why);
                }
                self.next(id)
            }
        }
    }

    /// A file item of the thread `id`.
    fn changes(&mut self, id: &str, item: &Value) {
        if item["type"] == "fileChange" {
            let changes = (id.into(), item["changes"].clone());
            self.changes.insert(word(item, "id").into(), changes);
        }
    }

    /// Something a thread did.
    fn told(&mut self, method: &str, params: &Value) -> io::Result<()> {
        if method == "serverRequest/resolved" {
            let key = key(&params["requestId"]);
            if let Some(request) = self.requests.remove(&key)
                && let Some(thread) = self.thread(&request.root)
            {
                thread.session.answered(&key, None);
            }
            return Ok(());
        }
        let (item, ended) = (&params["item"], method == "item/completed");
        let id = word(params, "threadId").to_owned();
        self.changes(&id, item);
        if method == "turn/completed" {
            self.changes.retain(|_, (whose, _)| *whose != id);
        }
        let Some(thread) = self.thread(&id) else {
            return Ok(());
        };
        match method {
            "turn/started" => thread.begin(word(&params["turn"], "id")),
            "turn/completed" => {
                let turn = &params["turn"];
                thread.end(
                    word(turn, "status") == "interrupted",
                    turn["error"]["message"].as_str(),
                );
                self.requests.retain(|_, one| one.root != id);
                return self.next(&id);
            }
            "item/agentMessage/delta" => {
                thread
                    .session
                    .text(word(params, "itemId"), word(params, "delta"));
            }
            "item/started" | "item/completed" => thread.item(item, ended),
            _ => {}
        }
        Ok(())
    }

    /// What comes after a turn: the page's next prompt, or what the turn left open.
    fn next(&mut self, id: &str) -> io::Result<()> {
        let Some(thread) = self.thread(id).filter(|one| !one.is_busy()) else {
            return Ok(());
        };
        if let Some(next) = thread.later.pop_front() {
            return self.start(id, Some(next.id), (&next.text, &next.pictures), None);
        }
        thread.ask_plan();
        self.let_go(id);
        Ok(())
    }

    fn asked(&mut self, id: Value, method: String, params: Value) {
        let from = word(&params, "threadId");
        let root = match self.known.get(from) {
            Some(Known::Own(_)) => from.to_owned(),
            Some(Known::Helper(root)) => root.clone(),
            _ => return,
        };
        let changes = self.changes.get(word(&params, "itemId"));
        let changes = changes.map_or(Value::Null, |(_, changes)| changes.clone());
        let key = key(&id);
        let Some(thread) = self.thread(&root) else {
            return;
        };
        let Some(ask) = asks::asked(&method, &params, &changes, &thread.folder) else {
            return;
        };
        thread.session.ask(&key, &ask);
        let request = Request {
            id,
            root,
            method,
            params,
        };
        self.requests.insert(key, request);
    }

    fn carry_out(&mut self, id: &str, order: Order) -> io::Result<()> {
        match order {
            Order::Prompt(prompt) => {
                let Some(thread) = self.thread(id) else {
                    return Ok(());
                };
                if let Some(about) = thread.takes(id, &prompt) {
                    let wanted = Wanted::Into(id.into(), prompt);
                    return self.rpc.call("turn/steer", &about, wanted);
                }
                thread.later.push_back(prompt);
                self.next(id)
            }
            Order::Stop => {
                let Some(turn) = self.thread(id).and_then(|one| one.turn.clone()) else {
                    return Ok(());
                };
                let about = json!({"threadId": id, "turnId": turn});
                self.rpc.call("turn/interrupt", &about, Wanted::Nothing)
            }
            Order::Answer {
                id: ask,
                allow,
                answers,
                ..
            } => {
                let answers = answers.as_ref().filter(|_| allow);
                if let Some(request) = self.requests.remove(&ask) {
                    let result = asks::answer(&request.method, &request.params, allow, answers);
                    self.rpc.reply(&request.id, &result)?;
                    if let Some(thread) = self.thread(&request.root) {
                        thread.session.answered(&ask, Some((allow, answers)));
                    }
                    return Ok(());
                }
                let Some(thread) = self.thread(id) else {
                    return Ok(());
                };
                let Some((aside, text)) = thread.follow(&ask, allow, answers) else {
                    return Ok(());
                };
                if let Some(turn) = &thread.turn {
                    let input = json!([{"type": "text", "text": text}]);
                    let about = json!({"threadId": id, "input": input, "expectedTurnId": turn});
                    let wanted = Wanted::Steer(id.into(), text);
                    return self.rpc.call("turn/steer", &about, wanted);
                }
                // Its terminal begins a plan with these words and this mode.
                let mode = matches!(aside, Aside::Plan(_))
                    .then(|| json!({"mode": "default", "settings": {"model": thread.model}}));
                self.start(id, None, (&text, &[]), mode)
            }
        }
    }

    fn start(
        &mut self,
        id: &str,
        prompt: Option<String>,
        (text, pictures): (&str, &[String]),
        mode: Option<Value>,
    ) -> io::Result<()> {
        let Some(thread) = self.thread(id) else {
            return Ok(());
        };
        let mut about = json!({"threadId": id});
        let method = match (prompt.as_deref(), command(text)) {
            (Some(prompt), Some(("compact", _))) => {
                thread.session.said(Some(prompt), "", "");
                "thread/compact/start"
            }
            (Some(prompt), Some((name, _))) => {
                let own = TERMINAL.split_whitespace().any(|one| one == name);
                let why = if own { "terminal" } else { "unknown" };
                thread.session.refuse(prompt, why);
                return self.next(id);
            }
            _ => {
                about["input"] = input(text, pictures);
                about["clientUserMessageId"] = json!(prompt);
                if let Some(mode) = mode {
                    about["collaborationMode"] = mode;
                }
                "turn/start"
            }
        };
        thread.starting = true;
        self.rpc
            .call(method, &about, Wanted::Turn(id.into(), prompt))
    }
}
