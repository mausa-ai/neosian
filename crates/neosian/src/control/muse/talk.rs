//! One session of Muse's terminal, joined as a second driver of it.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use uuid::Uuid;

use super::asks;
use crate::control::rpc::{Message, Rpc, Wire};
use crate::control::session::{Ask, Order, Session};

/// The most steps of one command that an answer is given for.
const STEPS: u8 = 60;
/// Muse's own commands, which its terminal carries out itself.
const TERMINAL: &str = "login logout clear new name rename resume fork rewind side btw init \
    deep-research subagents model models settings config keymap help theme onboarding rules \
    memory export copy recap skills skill plugins effort fast eco goal cron feedback bug voice \
    exit quit stop mcp status context usage cost upgrade permissions tasks ts ps workflows vim \
    remote-control questions hud";

pub type Opened<'a> = &'a mut dyn FnMut(&str, &Path) -> Session;

enum Wanted {
    Ready,
    Joined,
    Skills,
    /// What is open now, asked for when joining.
    Open,
    /// The step of a call that is next, for this answer, and how many more may follow.
    Step(String, bool, u8),
    Decided(String, bool, u8),
    /// Whether this other session is open in the same terminal.
    Moved(String),
    /// An answer to a question.
    Given(String),
    /// A prompt of the page.
    Turn(String),
    /// The page's wish for a shorter context.
    Compact,
    Nothing,
}

/// A question that is open.
struct Open {
    params: Value,
    ask: Ask,
    call: bool,
    /// What the page answered, until Muse has it.
    page: Option<(bool, Option<BTreeMap<String, String>>)>,
}

pub struct Talk<Line> {
    rpc: Rpc<Line, Wanted>,
    pub id: String,
    /// The session that the terminal shows now, if it is another one.
    pub moved: Option<String>,
    session: Option<Session>,
    folder: PathBuf,
    turn: Option<String>,
    /// The page's prompts, by the command that sent each.
    sent: BTreeMap<String, String>,
    /// The page's prompt that asked for a shorter context, until Muse begins it.
    compact: Option<String>,
    /// The commands that gave Muse an answer from the page.
    given: BTreeSet<String>,
    open: BTreeMap<String, Open>,
    /// What the user can call with a slash, and Muse's name for it.
    skills: BTreeMap<String, String>,
    /// The messages of the agent that are told as they grow.
    words: BTreeSet<String>,
    /// The calls that the page has seen begin.
    calls: BTreeSet<String>,
}

fn word<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}

fn key(id: &str) -> String {
    format!("muse-{id}")
}

/// What a call gave back. Muse's shell wraps it in facts about the run.
fn output(item: &Value) -> String {
    let text = word(item, "visibleOutput");
    let inner = serde_json::from_str::<Value>(text).ok();
    let inner = inner.and_then(|inner| inner["output"].as_str().map(str::to_owned));
    inner.unwrap_or_else(|| text.to_owned())
}

impl<Line: Wire> Talk<Line> {
    pub fn new(line: Line, id: &str) -> io::Result<Self> {
        let mut talk = Self {
            rpc: Rpc::new(line),
            id: id.into(),
            moved: None,
            session: None,
            folder: PathBuf::new(),
            turn: None,
            sent: BTreeMap::new(),
            compact: None,
            given: BTreeSet::new(),
            open: BTreeMap::new(),
            skills: BTreeMap::new(),
            words: BTreeSet::new(),
            calls: BTreeSet::new(),
        };
        let name = json!({"name": "neosian_remote", "version": env!("CARGO_PKG_VERSION")});
        // Muse counts the words that follow `/compact` among its experimental ones.
        let hello = json!({"clientInfo": name, "capabilities": {"experimentalApi": true}});
        talk.rpc.call("initialize", &hello, Wanted::Ready)?;
        Ok(talk)
    }

    /// One look for news of the session, and of its page. An error is its end.
    pub fn step(&mut self, longest: Duration, open: Opened) -> io::Result<()> {
        if let Some(message) = self.rpc.next(longest)? {
            self.hear(message, open)?;
        }
        let orders = self.session.as_mut().map_or(vec![], Session::orders);
        for order in orders {
            self.carry_out(order)?;
        }
        Ok(())
    }

    /// Another session began to run. Each terminal has its own, and says of those of
    /// others that they are not loaded.
    pub fn look_at(&mut self, id: &str) -> io::Result<()> {
        let wanted = Wanted::Moved(id.into());
        self.rpc
            .call("session/read", &json!({"sessionId": id}), wanted)
    }

    pub fn close(&mut self) {
        if let Some(session) = &mut self.session {
            session.close();
        }
    }

    /// Something Muse is to do, by an ID that comes back with what came of it.
    fn command(&mut self, method: &str, mut params: Value, wanted: Wanted) -> io::Result<String> {
        // Muse wants the time in each ID.
        let id = Uuid::now_v7().to_string();
        params["sessionId"] = json!(self.id);
        params["commandId"] = json!(id);
        self.rpc.call(method, &params, wanted)?;
        Ok(id)
    }

    fn look(&mut self, method: &str, wanted: Wanted) -> io::Result<()> {
        self.rpc
            .call(method, &json!({"sessionId": self.id}), wanted)
    }

    fn hear(&mut self, message: Message<Wanted>, open: Opened) -> io::Result<()> {
        match message {
            Message::Answer(Wanted::Ready, answer) => {
                answer.map_err(io::Error::other)?;
                self.rpc.tell("initialized")?;
                self.command("session/resume", json!({}), Wanted::Joined)?;
            }
            Message::Answer(Wanted::Joined, answer) => {
                self.joined(&answer.map_err(io::Error::other)?, open)?;
            }
            Message::Answer(Wanted::Skills, Ok(found)) => {
                for one in found["skills"].as_array().into_iter().flatten() {
                    let selector = word(one, "selector");
                    let others = one["aliases"].as_array().into_iter().flatten();
                    for name in others.filter_map(Value::as_str).chain([selector]) {
                        self.skills.insert(name.into(), selector.into());
                    }
                }
            }
            Message::Answer(Wanted::Open, Ok(found)) => {
                for (list, call) in [("approvals", true), ("userInputs", false)] {
                    for one in found[list].as_array().into_iter().flatten() {
                        self.asked(one, call);
                    }
                }
            }
            Message::Answer(Wanted::Step(id, allow, left), Ok(found)) => {
                self.decide(&id, allow, left, &found["approvals"])?;
            }
            Message::Answer(Wanted::Decided(id, allow, left), answer) => {
                // The page showed the whole command; Muse asks for each step of it.
                let over = answer.is_ok_and(|found| found["terminal"] == true);
                if !over && left > 0 {
                    self.look("approval/listPending", Wanted::Step(id, allow, left - 1))?;
                }
            }
            Message::Answer(Wanted::Moved(id), Ok(found)) => {
                if matches!(found["session"]["status"].as_str(), Some(status) if status != "notLoaded")
                {
                    self.moved = Some(id);
                }
            }
            Message::Answer(Wanted::Given(id), Err(why)) => self.stands(&key(&id), &why),
            Message::Answer(Wanted::Turn(prompt), Err(why)) => {
                self.sent.retain(|_, one| *one != prompt);
                if let Some(session) = &mut self.session {
                    session.refuse(&prompt, &why);
                }
            }
            Message::Answer(Wanted::Compact, answer) => {
                let why = match &answer {
                    Err(why) => Some(&**why),
                    // It has nothing to make shorter, and says so in a word.
                    Ok(found) if found["status"] == "noop" => Some(word(found, "reason")),
                    Ok(_) => None,
                };
                let prompt = why.and_then(|_| self.compact.take());
                if let (Some(why), Some(prompt), Some(session)) = (why, prompt, &mut self.session) {
                    session.refuse(&prompt, why);
                }
            }
            Message::Answer(..) => {}
            Message::Said(_, method, params) => self.told(&method, &params)?,
        }
        Ok(())
    }

    fn joined(&mut self, found: &Value, open: Opened) -> io::Result<()> {
        let about = &found["session"];
        self.folder = PathBuf::from(word(about, "workspaceRoot"));
        let mut session = open(&self.id, &self.folder);
        session.model(word(about, "modelId"));
        self.session = Some(session);
        // What the running turn did before is told now.
        if let Some(turn) = about["activeTurnId"].as_str() {
            self.begin(turn);
            let items = found["history"]["items"].as_array();
            for one in items.into_iter().flatten() {
                if one["turnId"] == turn {
                    self.item(one, one["status"] != "inProgress");
                }
            }
        }
        self.look("skill/list", Wanted::Skills)?;
        self.look("approval/listPending", Wanted::Open)
    }

    fn begin(&mut self, turn: &str) {
        self.turn = Some(turn.into());
        if let Some(session) = &mut self.session {
            session.begin();
        }
    }

    /// Something the session did.
    fn told(&mut self, method: &str, params: &Value) -> io::Result<()> {
        if params["sessionId"].as_str().is_some_and(|id| id != self.id) {
            return Ok(());
        }
        let id = word(params, "itemId");
        match method {
            "turn/started" => self.begin(word(params, "turnId")),
            "turn/completed" => {
                self.turn = None;
                self.open.clear();
                self.words.clear();
                self.calls.clear();
                let stopped = params["terminal"] == "cancelled";
                let error = params["error"]["message"].as_str();
                let failed = (params["terminal"] == "failed")
                    .then(|| error.or(params["reason"].as_str()).unwrap_or("failed"));
                if let Some(session) = &mut self.session {
                    session.end(stopped, failed, None);
                }
            }
            "item/delta" if self.words.contains(id) => {
                if params["field"].as_str().is_none_or(|field| field == "text")
                    && let Some(session) = &mut self.session
                {
                    session.text(id, word(params, "delta"));
                }
            }
            "item/started" => self.item(&params["item"], false),
            "item/completed" => self.item(&params["item"], true),
            "approval/request" | "approval/requested" => self.asked(params, true),
            "userInput/request" | "userInput/requested" => self.asked(params, false),
            "approval/resolved" => self.settled(word(params, "approvalId"), params),
            "userInput/settled" => self.settled(word(params, "userInputId"), params),
            "session/modelChanged" => {
                if let Some(session) = &mut self.session {
                    session.model(word(params, "modelId"));
                }
            }
            "session/closed" => return Err(io::ErrorKind::ConnectionAborted.into()),
            _ => {}
        }
        Ok(())
    }

    fn item(&mut self, one: &Value, ended: bool) {
        let Some(session) = &mut self.session else {
            return;
        };
        let (id, text) = (word(one, "itemId"), word(one, "text"));
        let (tool, about) = match word(one, "kind") {
            "userMessage" => {
                let page = self.sent.remove(word(one, "commandId"));
                return session.said(page.as_deref(), text, "terminal");
            }
            "peerMessage" | "scheduledFire" => {
                let text = if text.is_empty() {
                    word(one, "fallbackText")
                } else {
                    text
                };
                return if ended {
                    session.said(None, text, "other")
                };
            }
            "agentMessage" => {
                if self.words.insert(id.into()) {
                    session.text(id, text);
                }
                return;
            }
            // The question itself is on the page.
            "toolCall" if word(one, "tool") == "request_user_input" => return,
            "toolCall" => (word(one, "tool"), asks::about(&one["args"], &self.folder)),
            "compaction" => return self.compacts(one, ended),
            "userShell" => ("Shell", word(one, "commandText").to_owned()),
            _ => return,
        };
        if self.calls.insert(id.into()) {
            session.tool(id, tool, &about);
        }
        if ended {
            session.done(id, one["status"] == "completed", &output(one));
        }
    }

    /// Muse makes its context shorter, which is no turn. It works meanwhile all the same.
    fn compacts(&mut self, one: &Value, ended: bool) {
        let Some(session) = &mut self.session else {
            return;
        };
        let id = word(one, "itemId");
        if self.calls.insert(id.into()) {
            if self.turn.is_none() {
                session.begin();
            }
            if let Some(prompt) = self.compact.take() {
                session.said(Some(&prompt), "", "");
            }
            session.tool(id, "Compact", "");
        }
        if ended {
            session.done(id, one["outcome"] == "compacted", "");
            if self.turn.is_none() {
                self.calls.clear();
                session.end(false, None, None);
            }
        }
    }

    fn asked(&mut self, params: &Value, call: bool) {
        let id = word(params, if call { "approvalId" } else { "userInputId" });
        let (Some(session), false) = (&mut self.session, self.open.contains_key(id)) else {
            return;
        };
        let ask = if call {
            asks::permission(params, &self.folder)
        } else {
            asks::question(params)
        };
        session.ask(&key(id), &ask);
        let open = Open {
            params: params.clone(),
            ask,
            call,
            page: None,
        };
        self.open.insert(id.into(), open);
    }

    /// The first answer counted: the page's, if one of its commands gave it.
    fn settled(&mut self, id: &str, params: &Value) {
        let Some(open) = self.open.remove(id) else {
            return;
        };
        let page = params["decidedByCommandId"].as_str();
        let page = page.is_some_and(|command| self.given.contains(command));
        let page = open.page.filter(|_| page);
        if let Some(session) = &mut self.session {
            let page = page.as_ref().map(|(allow, all)| (*allow, all.as_ref()));
            session.answered(&key(id), page);
        }
    }

    /// An answer did not count, and nobody else gave one.
    fn stands(&mut self, key: &str, why: &str) {
        let id = key.trim_start_matches("muse-");
        if let (Some(session), Some(open)) = (&mut self.session, self.open.get_mut(id)) {
            open.page = None;
            why.clone_into(&mut open.ask.why);
            session.again(key, &open.ask);
        }
    }

    fn decide(&mut self, id: &str, allow: bool, left: u8, all: &Value) -> io::Result<()> {
        let mut all = all.as_array().into_iter().flatten();
        let Some(now) = all.find(|one| word(one, "approvalId") == id) else {
            return Ok(()); // It is answered, and Muse says by whom.
        };
        let Some(choice) = asks::choice(now, allow) else {
            self.stands(&key(id), &crate::control::words::say("ask_terminal"));
            return Ok(());
        };
        let about = json!({"approvalId": id, "requirementId": now["currentRequirementId"],
            "choiceId": choice});
        let wanted = Wanted::Decided(id.into(), allow, left);
        let command = self.command("approval/decide", about, wanted)?;
        self.given.insert(command);
        Ok(())
    }

    fn carry_out(&mut self, order: Order) -> io::Result<()> {
        match order {
            Order::Prompt { id, text } => self.prompt(&id, &text),
            Order::Stop => {
                let Some(turn) = &self.turn else {
                    return Ok(());
                };
                let about = json!({"turnId": turn});
                self.command("turn/interrupt", about, Wanted::Nothing)?;
                Ok(())
            }
            Order::Answer {
                id, allow, answers, ..
            } => {
                let id = id.trim_start_matches("muse-").to_owned();
                let Some(open) = self.open.get_mut(&id).filter(|open| open.page.is_none()) else {
                    return Ok(());
                };
                let answers = answers.filter(|_| allow && !open.call);
                open.page = Some((allow, answers.clone()));
                if open.call {
                    let wanted = Wanted::Step(id, allow, STEPS);
                    return self.look("approval/listPending", wanted);
                }
                let mut about = json!({"userInputId": id});
                let method = if let Some(answers) = &answers {
                    about["answers"] = asks::answers(&open.params, answers);
                    "userInput/answer"
                } else {
                    "userInput/cancel"
                };
                let command = self.command(method, about, Wanted::Given(id))?;
                self.given.insert(command);
                Ok(())
            }
        }
    }

    /// A prompt of the page goes into Muse's own queue, which its terminal shows too.
    fn prompt(&mut self, id: &str, text: &str) -> io::Result<()> {
        let mut about = json!({"ifBusy": "queue"});
        if let Some((name, rest)) = crate::control::session::command(text) {
            if let Some(selector) = self.skills.get(name) {
                about["input"] = json!([{"type": "skill", "selector": selector}]);
                if !rest.is_empty() {
                    about["input"][0]["arguments"] = json!(rest);
                }
            } else if name == "compact" {
                if !rest.is_empty() {
                    about["instructions"] = json!(rest);
                }
                self.compact = Some(id.into());
                self.command("session/compact", about, Wanted::Compact)?;
                return Ok(());
            } else {
                let own = TERMINAL.split_whitespace().any(|one| one == name);
                if let Some(session) = &mut self.session {
                    session.refuse(id, if own { "terminal" } else { "unknown" });
                }
                return Ok(());
            }
        } else {
            about["input"] = json!([{"type": "text", "text": text}]);
        }
        let command = self.command("turn/start", about, Wanted::Turn(id.into()))?;
        self.sent.insert(command, id.into());
        Ok(())
    }
}
