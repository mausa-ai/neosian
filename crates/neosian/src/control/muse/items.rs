//! What Muse says of one item of a session, in the page's words.

use std::path::Path;

use serde_json::{Value, json};

use super::asks;
use super::talk::word;

/// What a call gave back. Muse's shell wraps it in facts about the run.
pub fn output(item: &Value) -> String {
    let text = word(item, "visibleOutput");
    let inner = serde_json::from_str::<Value>(text).ok();
    let inner = inner.and_then(|inner| inner["output"].as_str().map(str::to_owned));
    inner.unwrap_or_else(|| text.to_owned())
}

/// A step of the agent: its name and what it is about.
pub fn step<'a>(one: &'a Value, folder: &Path) -> Option<(&'a str, String)> {
    match word(one, "kind") {
        "toolCall" => Some((word(one, "tool"), asks::about(&one["args"], folder))),
        "userShell" => Some(("Shell", word(one, "commandText").to_owned())),
        _ => None,
    }
}

/// What came from another agent or at its time.
pub fn brought(one: &Value) -> &str {
    let text = word(one, "text");
    if text.is_empty() {
        word(one, "fallbackText")
    } else {
        text
    }
}

/// One item of a turn that was over when this joined.
pub fn earlier(one: &Value, folder: &Path) -> Option<Value> {
    let said = |from: &str, text: &str| Some(json!({"from": from, "text": text}));
    match word(one, "kind") {
        "userMessage" => said("terminal", word(one, "text")),
        "agentMessage" => said("agent", word(one, "text")),
        "peerMessage" | "scheduledFire" => said("other", brought(one)),
        _ => step(one, folder).map(|(tool, detail)| {
            let ok = one["status"] == "completed";
            json!({"tool": tool, "detail": detail, "output": output(one), "ok": ok})
        }),
    }
}
