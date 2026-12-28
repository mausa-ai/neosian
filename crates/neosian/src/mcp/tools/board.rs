//! The `board` tool: what agents plan and decide together, alone or in a chat,
//! served wherever the `chat` tool is.

use serde_json::{Map, Value};

use super::{Outcome, Tool, text};
use crate::assets::{BOARD, block, mapping};
use crate::chat::act_board::{COMMANDS, Request};
use crate::mcp::schema::{Field, Kind, Presence};
use crate::mcp::server::Server;

pub const NAME: &str = "board";

const fn optional(name: &'static str, kind: Kind) -> Field {
    Field {
        name,
        kind,
        presence: Presence::Optional,
    }
}

const FIELDS: [Field; 14] = [
    Field {
        name: "command",
        kind: Kind::Literal(&COMMANDS),
        presence: Presence::Required,
    },
    optional("task", Kind::Str),
    optional("title", Kind::Str),
    optional("text", Kind::Str),
    optional("link", Kind::Str),
    optional("finishes", Kind::Bool),
    optional("after", Kind::Str),
    optional("take", Kind::Bool),
    optional("take_over", Kind::Bool),
    optional("by_user", Kind::Bool),
    optional("board", Kind::Str),
    optional("chat", Kind::Str),
    optional("confirm", Kind::Str),
    optional("session", Kind::Str),
];

pub fn tool() -> Tool {
    Tool {
        name: NAME,
        description: block(BOARD, "tool").expect("board.yaml carries the tool"),
        params: mapping(BOARD, "params").expect("board.yaml carries the params"),
        fields: &FIELDS,
        read_only: false,
        destructive: false,
        call,
    }
}

fn call(server: &Server, arguments: &Map<String, Value>) -> Outcome {
    let Some(config) = server.chat() else {
        return Outcome::fail(format!("Tool '{NAME}' not found"));
    };
    let owned = |key: &str| text(arguments, key).map(str::to_owned);
    let yes = |key: &str| arguments.get(key) == Some(&Value::Bool(true));
    let request = Request {
        command: owned("command").unwrap_or_default(),
        board: owned("board"),
        task: owned("task"),
        title: owned("title"),
        text: owned("text"),
        link: owned("link"),
        finishes: yes("finishes"),
        after: owned("after"),
        chat: owned("chat"),
        confirm: owned("confirm"),
        take: yes("take"),
        take_over: yes("take_over"),
        by_user: yes("by_user"),
        session: owned("session"),
    };
    match request.act(config.home(), config.agent()) {
        Ok(answer) => Outcome::ok(answer.text),
        Err(fail) => Outcome::fail(fail.text()),
    }
}
