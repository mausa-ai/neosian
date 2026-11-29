//! Muse Code's `exec --json` read for the record (X6b), from 1.4.25's live
//! runs (record/investigation-2026-11-29, section 1):
//!
//! - Every line names its stream: the session's (`kind` `session`, the ID
//!   neosian chose) and its usage stream under the same ID; a line of either
//!   kind under another ID contradicts the turn.
//! - A tool call's result is one `tool.result` with its `call_id`, the tool's
//!   name and outcome, and its text; the call's arguments are not on stdout
//!   (only in Muse's own session log), so the record keeps the name and the
//!   result, a failed one included.
//! - The turn completed on `run.terminal.completed`, nothing contradicted:
//!   its `text` is the answer. `run.terminal.failed` or a stream without a
//!   terminal event does not complete it. The watcher also needs exit 0.

use serde_json::{Map, Value, json};

use super::Said;
use crate::harness::muse::text;

/// What the record holds of a Muse Code turn while it runs.
#[derive(Default)]
pub struct Reader {
    session: Option<String>,
    broken: bool,
    done: bool,
}

impl Reader {
    /// What the reader holds of the turn, in bytes.
    pub fn held(&self) -> u64 {
        self.session.as_ref().map_or(0, String::len) as u64
    }

    pub fn line(&mut self, event: &Map<String, Value>) -> Vec<Said> {
        if self.done {
            return Vec::new();
        }
        let mut said = Vec::new();
        let stream = event.get("stream");
        let kind = text(stream.and_then(|s| s.get("kind"))).unwrap_or_default();
        let id = text(stream.and_then(|s| s.get("id")));
        if matches!(kind, "session" | "exec.usage") {
            match (&self.session, id) {
                (None, Some(session)) if kind == "session" => {
                    self.session = Some(session.to_string());
                    said.push(Said::Session(session.to_string()));
                }
                (Some(known), Some(session)) if known == session => {}
                _ => self.broken = true,
            }
        }
        let payload = event.get("payload");
        let field = |name: &str| payload.and_then(|p| p.get(name));
        match text(event.get("payload_type")).unwrap_or_default() {
            "tool.result" => {
                let facts = field("correlation_facts");
                let name = text(facts.and_then(|f| f.get("tool_name"))).unwrap_or("tool");
                let outcome = facts.and_then(|f| f.get("outcome")).cloned();
                said.push(Said::Tool {
                    id: text(field("call_id")).map(str::to_string),
                    name: name.to_string(),
                    input: json!({}),
                    response: json!({"text": field("text"), "outcome": outcome}),
                });
            }
            "run.terminal.completed" => {
                self.done = true;
                let answer = text(field("text")).filter(|_| !self.broken && self.session.is_some());
                match answer {
                    Some(answer) => {
                        said.extend([Said::Answer(answer.to_string()), Said::Completed])
                    }
                    None => said.push(Said::Failed),
                }
            }
            "run.terminal.failed" => {
                self.done = true;
                said.push(Said::Failed);
            }
            _ => {}
        }
        said
    }
}

#[cfg(test)]
mod tests;
