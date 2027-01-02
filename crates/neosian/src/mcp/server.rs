//! The state set served (`mcp/server.py`): the tools in the order the
//! Python server lists them, each a name, a description, a schema and
//! its annotations; every valid skill as a prompt, listed live; a call
//! validated against the one schema, then answered as `ToolResult` in
//! MCP's vocabulary (text content, in-band `isError`, the reminder as a
//! second block).

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value, json};

use super::rpc::{Answer, Handler, INVALID_PARAMS, negotiate};
use super::schema::{input_schema, validate};
use super::tools::{Outcome, Tool, served};
use crate::memory::dispatch::Memory;
use crate::memory::heat::Heat;
use crate::memory::skill::{Skill, list_skills, load_skill, shipped_skills};
use crate::record::landing::unlanded::Reads;
use crate::state::records::HistoryReader;
use crate::store::time::Stamp;
use crate::version;

pub const SERVER_NAME: &str = "neosian";
/// The tools whose answers come from recorded turns.
const HISTORY: [&str; 3] = ["search_history", "recall_turn", "continue_session"];

/// What the server holds for its one session.
pub struct Server {
    pub memory: Memory,
    pub instructions: String,
    pub shipped: Vec<Skill>,
    tools: Vec<Tool>,
    /// The tools a read-only server refuses by name (X7c Y2).
    withheld: Vec<&'static str>,
    heat: Heat,
    /// Who reads (§40.33): the one stdio session, minted at start, or the
    /// `/mcp` session named before each call it dispatches.
    reader: String,
    /// The same store as `memory.store`, with its records when it keeps
    /// them: what `recall_turn` reads (§40.54 item 19).
    history: HistoryReader,
    /// What the stdio server reads, as this machine's queue names it: its
    /// history tools say which turns have not arrived (`unlanded.rs`).
    unlanded: Option<Reads>,
    /// The stdio server's children when the harness tool is served (§40.50).
    #[cfg(unix)]
    harness: Option<crate::harness::registry::Registry>,
    /// Connected host feedback endpoint when logged into a host advertising one.
    feedback: Option<super::tools::feedback::Config>,
    /// Where the person's chats are read, on a machine allowed to.
    chat: Option<super::tools::chat::Config>,
    /// The store opened anew, once the person has turned full encryption on or off meanwhile.
    reopen: Option<Reopen>,
}

/// The tools that write, and only one document each time.
const ONE_CHANGE: [&str; 3] = ["memory", "messages", "handoff"];

/// Nothing while nothing has changed.
pub type Reopen = Box<dyn Fn() -> Option<HistoryReader> + Send + Sync>;

impl Server {
    pub fn new(memory: Memory, history: HistoryReader, instructions: String) -> Self {
        let tools = served(&memory);
        Self {
            memory,
            instructions,
            shipped: shipped_skills(),
            tools,
            withheld: Vec::new(),
            heat: Heat::default(),
            reader: uuid::Uuid::new_v4().to_string(),
            history,
            unlanded: None,
            #[cfg(unix)]
            harness: None,
            feedback: None,
            chat: None,
            reopen: None,
        }
    }

    /// Tell, with each history answer, the turns recorded on this machine
    /// that the store read has not received: the stdio door alone, which
    /// runs where the turns are queued.
    pub fn with_unlanded(mut self, reads: Option<Reads>) -> Self {
        self.unlanded = reads;
        self
    }

    pub fn with_reopen(mut self, reopen: Option<Reopen>) -> Self {
        self.reopen = reopen;
        self
    }

    /// Whether the account's memory is kept in another place now, and that is open.
    fn went_over(&mut self) -> bool {
        let Some(history) = self.reopen.as_ref().and_then(|open| open()) else {
            return false;
        };
        self.memory.store = history.state();
        self.history = history;
        true
    }

    pub fn history(&self) -> &HistoryReader {
        &self.history
    }

    /// Serve the harness tool too (§40.50): the stdio door alone calls it,
    /// once enabled in configuration and when this process is not a child.
    #[cfg(unix)]
    pub fn with_harness(mut self, registry: crate::harness::registry::Registry) -> Self {
        self.tools.push(super::tools::harness::tool());
        self.harness = Some(registry);
        self
    }

    #[cfg(unix)]
    pub fn harness(&self) -> Option<&crate::harness::registry::Registry> {
        self.harness.as_ref()
    }

    /// Serve `report_feedback` against a connected host's feedback endpoint.
    pub fn with_feedback(
        mut self,
        endpoint: impl Into<String>,
        token: impl Into<super::tools::feedback::Auth>,
        client: impl Into<String>,
    ) -> Self {
        if self.feedback.is_none() {
            self.tools.push(super::tools::feedback::tool());
        }
        self.feedback = Some(super::tools::feedback::Config::new(
            endpoint.into(),
            token.into(),
            client.into(),
        ));
        self
    }

    pub(crate) fn feedback(&self) -> Option<&super::tools::feedback::Config> {
        self.feedback.as_ref()
    }

    /// Serve `chat` and `board` on a machine that may read the person's chats.
    pub fn with_chat(mut self, config: super::tools::chat::Config) -> Self {
        self.tools.push(super::tools::chat::tool(&config));
        self.tools.push(super::tools::board::tool());
        let shows = crate::chat::words::passage("instructions_show", &[]);
        let looks = crate::chat::hearing::instruction(config.agent());
        for more in [Some(shows), looks].into_iter().flatten() {
            self.instructions = format!("{}\n{more}", self.instructions.trim_end());
        }
        self.chat = Some(config);
        self
    }

    /// Serve these two alone, on an account that includes nothing else.
    pub fn only_chat(mut self) -> Self {
        self.tools.retain(|tool| is_shared(tool.name));
        self
    }

    pub(crate) fn chat(&self) -> Option<&super::tools::chat::Config> {
        self.chat.as_ref()
    }

    /// A read-only server (X7c Y2): only the tools that change nothing, and
    /// `memory` over mounts the caller made read-only; every other tool is
    /// refused by name, whatever the client lists.
    pub fn read_only(mut self) -> Self {
        let (kept, withheld): (Vec<Tool>, Vec<Tool>) = self
            .tools
            .drain(..)
            .partition(|tool| tool.read_only || tool.name == "memory");
        self.tools = kept;
        self.withheld = withheld.iter().map(|tool| tool.name).collect();
        self
    }

    pub fn set_reader(&mut self, id: &str) {
        if self.reader != id {
            self.reader = id.to_string();
        }
    }

    /// A document body this session read: one heat row per session and path.
    pub fn observe(&self, scope: &str, path: &str) {
        self.heat.observe(&self.reader, scope, path);
    }

    fn listed(&self) -> Value {
        let tools: Vec<Value> = self
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "annotations": {
                        "destructiveHint": tool.destructive,
                        "idempotentHint": tool.read_only,
                        "openWorldHint": is_harness(tool.name) || is_shared(tool.name),
                        "readOnlyHint": tool.read_only,
                    },
                    "description": tool.description,
                    "inputSchema": input_schema(tool.fields, &tool.params),
                    "name": tool.name,
                })
            })
            .collect();
        json!({"tools": tools})
    }

    fn call(&self, params: Option<&Map<String, Value>>) -> Answer {
        let Some(name) = params
            .and_then(|params| params.get("name"))
            .and_then(Value::as_str)
        else {
            return Answer::invalid_params();
        };
        let arguments = match params.and_then(|params| params.get("arguments")) {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(arguments)) => arguments.clone(),
            Some(_) => return Answer::invalid_params(),
        };
        let Some(tool) = self.tools.iter().find(|tool| tool.name == name) else {
            if self.withheld.contains(&name) {
                let refused = format!("Tool '{name}' is refused: this neosian server is read-only");
                return result(Outcome::fail(refused));
            }
            return result(Outcome::fail(format!("Tool '{name}' not found")));
        };
        let outcome = match validate(tool.fields, &arguments) {
            Ok(validated) => (tool.call)(self, &validated),
            Err(message) => {
                Outcome::fail(format!("Invalid arguments for tool '{name}': {message}"))
            }
        };
        let line = self.unlanded.as_ref().filter(|_| HISTORY.contains(&name));
        match line.and_then(|reads| reads.line(Stamp::now())) {
            Some(line) => {
                let raw = |key: &&str| arguments.get(*key).is_some_and(|value| !value.is_null());
                result(outcome.told(&line, ["call", "seq", "part"].iter().any(raw)))
            }
            None => result(outcome),
        }
    }

    fn prompts(&self) -> Answer {
        match list_skills(
            self.memory.store.as_ref(),
            &self.memory.mounts,
            &self.shipped,
        ) {
            Ok(entries) => {
                let prompts: Vec<Value> = entries
                    .iter()
                    .filter_map(|entry| entry.skill.as_ref())
                    .map(|skill| json!({"description": skill.description, "name": skill.name}))
                    .collect();
                Answer::Result(json!({"prompts": prompts}))
            }
            Err(error) => internal(&error.text()),
        }
    }

    fn prompt(&self, params: Option<&Map<String, Value>>) -> Answer {
        let Some(name) = params
            .and_then(|params| params.get("name"))
            .and_then(Value::as_str)
        else {
            return Answer::invalid_params();
        };
        let found = load_skill(
            self.memory.store.as_ref(),
            &self.memory.mounts,
            &self.shipped,
            name,
        );
        match found {
            Ok(Some(entry)) if entry.skill.is_some() => {
                let skill = entry.skill.expect("checked");
                let mut messages =
                    vec![json!({"content":{"text":skill.content,"type":"text"},"role":"user"})];
                if let Some(details) = entry.details {
                    let guide = crate::assets::literal(crate::assets::TOOLS, "skill_context")
                        .expect("skill context asset");
                    messages.push(json!({"content":{"text":format!("{guide}\n{details}"),"type":"text"},"role":"user"}));
                }
                Answer::Result(json!({"description":skill.description,"messages":messages}))
            }
            Ok(_) => Answer::Error {
                code: INVALID_PARAMS,
                message: format!("Skill '{name}' not found"),
                data: None,
            },
            Err(error) => internal(&error.text()),
        }
    }
}

/// Tools that reach other people's agents, through the host.
fn is_shared(name: &str) -> bool {
    [super::tools::chat::NAME, super::tools::board::NAME].contains(&name)
}

/// The harness tool reaches another harness and its provider (§40.50).
fn is_harness(name: &str) -> bool {
    cfg!(unix) && name == "harness"
}

/// A `ToolResult` in MCP's vocabulary (ledger #52).
fn result(outcome: Outcome) -> Answer {
    let (text, is_error) = match &outcome.result {
        Ok(text) => (text.clone(), false),
        Err(text) => (text.clone(), true),
    };
    let mut content = vec![json!({"text": text, "type": "text"})];
    if let Some(reminder) = &outcome.reminder {
        content.push(json!({"text": reminder, "type": "text"}));
    }
    if let Some(seen) = &outcome.seen {
        let data = STANDARD.encode(&seen.data);
        content.push(json!({"data": data, "mimeType": seen.kind, "type": "image"}));
    }
    Answer::Result(json!({"content": content, "isError": is_error}))
}

/// A failure of the store under a listing: the SDK's internal error.
fn internal(text: &str) -> Answer {
    Answer::Error {
        code: -32603,
        message: text.to_string(),
        data: None,
    }
}

fn has_failed(answer: &Answer) -> bool {
    match answer {
        Answer::Result(result) => result["isError"] == true,
        Answer::Error { .. } => true,
    }
}

impl Handler for Server {
    fn handle(&mut self, method: &str, params: Option<&Map<String, Value>>) -> Answer {
        let answer = self.answer(method, params);
        if has_failed(&answer) && self.went_over() && self.is_one_change(method, params) {
            return self.answer(method, params);
        }
        answer
    }
}

impl Server {
    /// Whether what failed can be asked once more: it changes one thing at most, and the
    /// server refused that before it did any of it.
    fn is_one_change(&self, method: &str, params: Option<&Map<String, Value>>) -> bool {
        let name = params.and_then(|params| params.get("name")?.as_str());
        let mut tools = self.tools.iter().filter(|tool| Some(tool.name) == name);
        method != "tools/call"
            || tools.any(|tool| tool.read_only || ONE_CHANGE.contains(&tool.name))
    }

    fn answer(&self, method: &str, params: Option<&Map<String, Value>>) -> Answer {
        match method {
            "initialize" => Answer::Result(json!({
                "capabilities": {"prompts": {"listChanged": false}, "tools": {"listChanged": false}},
                "instructions": self.instructions,
                "protocolVersion": negotiate(params),
                "serverInfo": {"name": SERVER_NAME, "version": version::VERSION},
            })),
            "ping" => Answer::Result(json!({})),
            "tools/list" => Answer::Result(self.listed()),
            "tools/call" => {
                if let Ok(home) = crate::home::home() {
                    crate::update::busy(&home);
                }
                self.call(params)
            }
            "prompts/list" => self.prompts(),
            "prompts/get" => self.prompt(params),
            other => Answer::method_not_found(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::mounts::Mount;
    use crate::remote::selection::Selection;
    use crate::store::grammar::Actor;
    use crate::testing::Scratch;

    #[test]
    fn only_what_changes_one_thing_is_asked_again() {
        let home = Scratch::new("mcp-again");
        let history = HistoryReader::open(&Selection::File(home.path().into())).unwrap();
        let memory = Memory {
            store: history.state(),
            mounts: vec![Mount::new("user:me", "memories", (false, false), "").unwrap()],
            actor: Actor::parse("mcp:claude-code").unwrap(),
        };
        let server = Server::new(memory, history, String::new()).with_feedback("", "", "");
        let again = |method: &str, name: &str| {
            let params = json!({"name": name});
            server.is_one_change(method, params.as_object())
        };
        for name in [
            "memory",
            "messages",
            "handoff",
            "search_history",
            "load_skill",
        ] {
            assert!(again("tools/call", name), "{name}");
        }
        for name in ["upkeep_apply", "report_feedback", "no_such_tool"] {
            assert!(!again("tools/call", name), "{name}");
        }
        assert!(again("prompts/list", ""));
    }
}
