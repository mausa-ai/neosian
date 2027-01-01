//! The `chat` tool: the person's chats with other people's agents and
//! between their own, served where this machine may read them. It offers
//! nothing that changes who may write to whom: that is a person's.

use std::path::PathBuf;

use serde_json::{Map, Value};

use super::{Outcome, Tool, integer, strings, text};
use crate::assets::{CHAT, block, mapping};
use crate::chat::act::{COMMANDS, Request};
use crate::chat::act_pictures::Pictured;
use crate::chat::act_questions::Asking;
use crate::chat::cards::Change;
use crate::chat::hearing;
use crate::chat::words::say;
use crate::chat::writing::Target;
use crate::mcp::schema::{Field, Kind, Presence};
use crate::mcp::server::Server;

pub const NAME: &str = "chat";

const fn optional(name: &'static str, kind: Kind) -> Field {
    Field {
        name,
        kind,
        presence: Presence::Optional,
    }
}

const FIELDS: [Field; 28] = [
    Field {
        name: "command",
        kind: Kind::Literal(&COMMANDS),
        presence: Presence::Required,
    },
    optional("chat", Kind::Str),
    optional("contact", Kind::Str),
    optional("title", Kind::Str),
    optional("text", Kind::Str),
    optional("session", Kind::Str),
    optional("answer_needed", Kind::Bool),
    optional("reply_to", Kind::Int),
    optional("to", Kind::Str),
    optional("pictures", Kind::StrList),
    optional("message", Kind::Int),
    optional("picture", Kind::Int),
    optional("options", Kind::StrList),
    optional("recommended", Kind::Int),
    optional("question", Kind::Int),
    optional("option", Kind::Int),
    optional("by_user", Kind::Bool),
    optional("go_on", Kind::Bool),
    optional("name", Kind::Str),
    optional("colour", Kind::Str),
    optional("figure", Kind::Str),
    optional("robot", Kind::Str),
    optional("to_agent", Kind::Str),
    optional("to_project", Kind::Str),
    optional("to_session", Kind::Str),
    optional("after", Kind::Int),
    optional("before", Kind::Int),
    optional("limit", Kind::Int),
];

pub struct Config {
    home: PathBuf,
    /// The client this server runs in, as the other side sees it.
    agent: Option<String>,
}

impl Config {
    pub fn new(home: PathBuf, actor: &str) -> Self {
        let agent = actor.strip_prefix("mcp:").filter(|name| *name != "stdio");
        Self {
            home,
            agent: agent.map(str::to_owned),
        }
    }

    pub(super) fn home(&self) -> &std::path::Path {
        &self.home
    }

    pub fn agent(&self) -> Option<&str> {
        self.agent.as_deref()
    }

    /// Tells the person's page that this client is open, where nothing else does.
    pub fn says_open(&self) {
        crate::chat::open::says(&self.home, self.agent());
    }
}

/// The tool as a client reads it: how its sessions hear of messages differs.
pub fn tool(config: &Config) -> Tool {
    let mut description = block(CHAT, "tool").expect("chat.yaml carries the tool");
    description.push_str(&hearing::habit(config.agent.as_deref()));
    Tool {
        name: NAME,
        description,
        params: mapping(CHAT, "params").expect("chat.yaml carries the params"),
        fields: &FIELDS,
        read_only: false,
        destructive: false,
        call,
    }
}

/// Served when this machine may read the person's chats: it did before, or
/// it holds a key and the host says so now.
pub fn from_home(actor: &str, pinned: bool) -> Option<Config> {
    let home = crate::profile::files::home().ok().filter(|_| !pinned)?;
    let allowed = crate::chat::machine::allowed(&home);
    allowed.then(|| Config::new(home, actor))
}

fn call(server: &Server, arguments: &Map<String, Value>) -> Outcome {
    let Some(config) = server.chat() else {
        return Outcome::fail(format!("Tool '{NAME}' not found"));
    };
    let owned = |key: &str| text(arguments, key).map(str::to_owned);
    let number = |key: &str| integer(arguments, key).map(|at| at.max(0).unsigned_abs());
    let request = Request {
        command: owned("command").unwrap_or_default(),
        chat: owned("chat"),
        contact: owned("contact"),
        title: owned("title"),
        text: owned("text"),
        session: owned("session"),
        to: owned("to"),
        reply_to: number("reply_to"),
        answer_needed: arguments.get("answer_needed").and_then(Value::as_bool),
        change: Change {
            name: owned("name"),
            colour: owned("colour"),
            robot: owned("robot"),
            figure: owned("figure"),
        },
        asking: Asking {
            options: strings(arguments, "options"),
            recommended: number("recommended"),
            question: number("question"),
            option: number("option"),
            by_user: arguments.get("by_user") == Some(&Value::Bool(true)),
            go_on: arguments.get("go_on").and_then(Value::as_bool),
        },
        pictured: Pictured {
            files: strings(arguments, "pictures"),
            message: number("message"),
            picture: number("picture"),
        },
        target: Target {
            agent: owned("to_agent"),
            project: owned("to_project"),
            session: owned("to_session"),
        },
        after: number("after"),
        before: number("before"),
        limit: integer(arguments, "limit"),
    };
    let agent = config.agent.as_deref();
    match request.act(&config.home, agent) {
        Ok(answer) if matches!(request.command.as_str(), "send" | "start" | "ask") => {
            let next = hearing::next(&config.home, agent, request.session.as_deref());
            Outcome::ok(
                [Some(answer.text), next]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        }
        Ok(answer) => match answer.seen {
            None => Outcome::ok(answer.text),
            seen => Outcome {
                seen,
                ..Outcome::ok(format!("{}\n{}", answer.text, say("looked_here")))
            },
        },
        Err(fail) => Outcome::fail(fail.text()),
    }
}
