//! What was said before a session was attached, as its agent still has it. It stays
//! in memory like everything here, so a page has it also where nothing is recorded.

use serde_json::{Map, Value, json};

use super::{Kept, PROMPT, SHOWN, cut};

/// How much of it: the newest parts, and no more than a page wants to read.
const PARTS: usize = 600;
const BYTES: usize = 1024 * 1024;
/// A step of long ago is there to be recognised, not to be read whole.
const STEP: usize = SHOWN / 4;

/// One part as an event: somebody's words, or a step with what came of it.
fn event(one: &Value) -> Option<String> {
    let word = |key: &str| one[key].as_str().filter(|text| !text.trim().is_empty());
    let short = |text: &str, longest| cut(text, longest).unwrap_or_else(|| text.to_owned());
    let mut event = Map::new();
    let mut put = |key: &str, value: Value| event.insert(key.into(), value);
    put("kind", json!("before"));
    // Not every agent knows when it was. The page then says nothing of the time.
    put("at", json!(word("at").filter(|at| at.len() <= 40)));
    if let Some(tool) = word("tool") {
        put("tool", json!(short(tool, 200)));
        put("detail", json!(short(word("detail").unwrap_or(""), STEP)));
        put("output", json!(short(word("output").unwrap_or(""), STEP)));
        put("ok", json!(one["ok"] != false));
    } else {
        let from = word("from").filter(|from| ["terminal", "other", "agent"].contains(from))?;
        let longest = if from == "agent" { SHOWN } else { PROMPT };
        put("from", json!(from));
        put("text", json!(short(word("text")?, longest)));
    }
    Some(Value::Object(event).to_string())
}

impl Kept {
    /// The agent tells of it once, before anything else, or not at all: pages count the
    /// events from the first.
    pub(super) fn begins_with(&mut self, all: &[Value]) {
        if self.first != 1 || !self.events.is_empty() {
            return;
        }
        let mut left = BYTES;
        for event in all.iter().rev().take(PARTS).filter_map(event) {
            let Some(rest) = left.checked_sub(event.len()) else {
                break;
            };
            left = rest;
            self.bytes += event.len();
            self.events.push_front(event);
        }
    }
}
