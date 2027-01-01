//! What the agent does now, in one line for the list of agents: the newest step of the turn that
//! runs, or what it asks. It stays while the agent thinks, as steps are often over at once.

use serde_json::{Map, Value, json};

use crate::chat::people::one_line;

/// As much as fits beside the figure, also on a wide page.
const TOOL: usize = 80;
const DETAIL: usize = 160;

#[derive(Default)]
pub(super) struct Doing {
    step: Option<String>,
    asks: Option<(String, String)>,
}

fn line(event: &Map<String, Value>) -> String {
    let word = |key: &str| event.get(key).and_then(Value::as_str).unwrap_or_default();
    let asked = event
        .get("questions")
        .and_then(|all| all[0]["question"].as_str());
    let detail = asked.unwrap_or_else(|| word("detail"));
    json!({"tool": one_line(word("tool"), TOOL), "detail": one_line(detail, DETAIL)}).to_string()
}

impl Doing {
    pub(super) fn hear(&mut self, kind: &str, event: &Map<String, Value>) {
        let id = event.get("id").and_then(Value::as_str).unwrap_or_default();
        match kind {
            "tool" => self.step = Some(line(event)),
            "ask" => self.asks = Some((id.to_owned(), line(event))),
            "answered" => {
                self.asks.take_if(|(one, _)| one == id);
            }
            "start" | "end" | "closed" => *self = Self::default(),
            _ => {}
        }
    }

    pub(super) fn said(&self) -> Option<&str> {
        let asked = self.asks.as_ref().map(|(_, line)| line);
        asked.or(self.step.as_ref()).map(String::as_str)
    }
}
