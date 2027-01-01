//! What a hook of Vibe or Antigravity was given, in one form for both. The payloads are in
//! the programs' own documents; those of the tests were written down from real sessions.

use std::path::Path;

use serde_json::{Map, Value};

use super::looks::{About, Kind};
use crate::control::session::{Ask, joined, named};

/// Something the program did.
#[derive(Debug, PartialEq)]
pub enum News {
    /// The turn of a prompt begins. `person` is false when none wrote it.
    Prompt {
        text: String,
        person: bool,
    },
    Model(String),
    /// A part of the answer, whole.
    Words(String),
    Tool {
        id: String,
        name: String,
        input: Value,
    },
    Done {
        id: String,
        ok: bool,
        output: String,
    },
    End {
        failed: Option<String>,
        /// It left something running that will bring it back.
        left: bool,
    },
}

/// Of which session it is, and what.
#[derive(Debug, PartialEq)]
pub struct Said {
    pub session: String,
    /// Of an agent that the session's own agent started. Its tools ask in the same window.
    pub child: bool,
    /// Where the program writes the conversation down.
    pub transcript: String,
    /// How many steps the conversation had before this turn, if it begins with this.
    pub steps: Option<u64>,
    /// The session ends with it.
    pub over: bool,
    pub news: Vec<News>,
}

fn word<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}

/// `file_system.bash` is the tool `bash`.
fn short(name: &str) -> String {
    name.rsplit('.').next().unwrap_or(name).to_owned()
}

pub fn read(kind: Kind, given: &Value) -> Option<Said> {
    match kind {
        Kind::Vibe => vibe(given),
        Kind::Agy => agy(given),
    }
}

fn vibe(given: &Value) -> Option<Said> {
    let id = || word(given, "tool_call_id").to_owned();
    let mut news = vec![];
    let mut over = false;
    match word(given, "hook_event_name") {
        "session_start" | "pre_llm" => {}
        "session_end" => over = true,
        "pre_agent" => news.push(News::Prompt {
            text: word(given, "prompt").to_owned(),
            person: matches!(word(given, "input_kind"), "user" | ""),
        }),
        "post_llm" => news.push(News::Words(word(given, "response_text").to_owned())),
        "pre_tool" => news.push(News::Tool {
            id: id(),
            name: short(word(given, "tool_name")),
            input: given["tool_input"].clone(),
        }),
        "post_tool" => {
            let ok = word(given, "tool_status") == "success";
            let output = &given["tool_output"];
            // A command says it as it was; everything else as the agent read it.
            let printed = ["stdout", "stderr"].map(|key| word(output, key));
            let printed = printed.into_iter().filter(|text| !text.is_empty());
            let printed = printed.collect::<Vec<_>>().join("\n");
            let output = match (output.get("stdout"), word(given, "tool_error")) {
                (_, error) if !ok && !error.is_empty() => error.to_owned(),
                (Some(_), _) => printed,
                (None, _) => word(given, "tool_output_text").to_owned(),
            };
            news.push(News::Done {
                id: id(),
                ok,
                output,
            });
        }
        "post_agent" => news.push(News::End {
            failed: None,
            left: false,
        }),
        "notification" if word(given, "notification_type") == "turn_failed" => {
            let why = word(given, "message").to_owned();
            news.push(News::End {
                failed: Some(why),
                left: false,
            });
        }
        _ => return None,
    }
    let model = word(given, "model");
    if !model.is_empty() {
        news.insert(0, News::Model(model.to_owned()));
    }
    Some(Said {
        session: word(given, "session_id").to_owned(),
        child: given["parent_session_id"].is_string(),
        transcript: String::new(),
        steps: None,
        over,
        news,
    })
}

fn agy(given: &Value) -> Option<Said> {
    let call = &given["toolCall"];
    let id = || match word(call, "id") {
        "" => given["stepIdx"].to_string(),
        id => id.to_owned(),
    };
    let mut news = vec![News::Model(word(given, "modelName").to_owned())];
    let mut steps = None;
    match word(given, "hookEventName") {
        "SessionStart" | "PostInvocation" => {}
        "PreInvocation" => {
            if given["invocationNum"] == 0 {
                steps = given["initialNumSteps"].as_u64();
                news.push(News::Prompt {
                    text: word(given, "lastUserInput").to_owned(),
                    person: true,
                });
            }
        }
        "PreToolUse" => news.push(News::Tool {
            id: id(),
            name: short(word(call, "name")),
            input: call["args"].clone(),
        }),
        "PostToolUse" => {
            let error = word(given, "error");
            let output = if error.is_empty() {
                word(given, "result")
            } else {
                error
            };
            news.push(News::Done {
                id: id(),
                ok: error.is_empty(),
                output: output.to_owned(),
            });
        }
        "Stop" => {
            let error = word(given, "error");
            news.push(News::End {
                failed: (!error.is_empty()).then(|| error.to_owned()),
                left: given["fullyIdle"] == false,
            });
        }
        _ => return None,
    }
    let session = word(given, "conversationId");
    let root = word(given, "rootConversationId");
    Some(Said {
        session: session.to_owned(),
        child: !root.is_empty() && root != session,
        transcript: word(given, "transcriptPath").to_owned(),
        steps,
        over: false,
        news,
    })
}

const COMMAND: [&str; 2] = ["command", "CommandLine"];
const FILE: [&str; 5] = ["file_path", "path", "TargetFile", "AbsolutePath", "Path"];
const BEFORE: [&str; 3] = ["old_string", "Target", "TargetContent"];
const AFTER: [&str; 5] = [
    "new_string",
    "Replacement",
    "ReplacementContent",
    "CodeContent",
    "content",
];
const WHY: [&str; 3] = ["description", "Description", "toolSummary"];
/// What else a call can be about, in a few words.
const ELSE: [&str; 6] = ["url", "Url", "query", "Query", "pattern", "SearchPath"];

fn plain(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

/// The first of these settings that is there. It is not told a second time.
fn take(left: &mut Map<String, Value>, keys: &[&str]) -> Option<String> {
    let found = keys
        .iter()
        .find(|key| left.get(**key).is_some_and(Value::is_string))?;
    left.remove(*found).map(|value| plain(&value))
}

/// A call as a question: whether it may happen, with everything that decides, and by what
/// its dialog is known.
pub fn question(name: &str, input: &Value, folder: &Path) -> (Ask, About) {
    let mut left = input.as_object().cloned().unwrap_or_default();
    let command = take(&mut left, &COMMAND);
    let file = if command.is_none() {
        take(&mut left, &FILE)
    } else {
        None
    };
    let about = match (&command, &file) {
        (Some(command), _) => About::Command(command.clone()),
        (None, Some(file)) => About::File(file.clone()),
        (None, None) => About::Other,
    };
    let file = file.map(|file| named(&file, folder));
    let detail = command.or(file).or_else(|| take(&mut left, &ELSE));
    let ask = Ask {
        tool: name.to_owned(),
        detail: detail.unwrap_or_default(),
        before: take(&mut left, &BEFORE),
        change: take(&mut left, &AFTER),
        why: take(&mut left, &WHY).unwrap_or_default(),
        more: joined(
            left.iter()
                .map(|(key, value)| Some(format!("{key}: {}", plain(value)))),
        ),
        ..Ask::default()
    };
    (ask, about)
}

#[cfg(test)]
#[path = "news_tests.rs"]
mod tests;
