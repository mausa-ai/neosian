//! Client readers (A1): a native session's hooks, and the client's own files
//! where its hooks do not carry a turn whole, as the recorder's events.

pub mod agy;
pub mod agy_window;
mod bounded;
mod stage;
pub mod vibe;
mod vibe_journal;

use crate::conversation::Error;
use crate::profile::model::Capture;
use crate::record::land::Landed;
use crate::record::payload::Payload;
use crate::record::settings::Settings;
use crate::record::spool::Spool;
use crate::store::grammar::Actor;
use std::io::Write;

/// Whether a client reader files this agent's hook call: not one the
/// harness watcher sends for a watched child (X6a).
pub fn reads(agent: &str, payload: &Payload) -> bool {
    matches!(agent, "agy" | "vibe") && !watched(payload)
}

/// A payload the harness watcher filed: already in the recorder's own
/// vocabulary, with the watcher's turn nonce as its generation. A client's
/// own hook names its native events.
pub fn watched(payload: &Payload) -> bool {
    use crate::record::payload::{PROMPT_EVENT, RESPONSE_EVENT, STOP_EVENT, TOOL_EVENT};
    let event = payload.get("hook_event_name").and_then(|e| e.as_str());
    let own = [PROMPT_EVENT, TOOL_EVENT, RESPONSE_EVENT, STOP_EVENT];
    let nonce = payload.get("generation_id").and_then(|g| g.as_str());
    event.is_some_and(|event| own.contains(&event))
        && nonce.is_some_and(|n| n.len() == 32 && n.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// One hook call of a client with a reader, under the session lock, after
/// consent and pause (the span's id, the writer, the event and the payload).
pub fn land(
    settings: &Settings,
    spool: &Spool,
    call: (&str, &Actor, &str, &Payload),
    policy: Option<&Capture>,
    err: &mut dyn Write,
) -> Result<Landed, Error> {
    if settings.agent == "vibe" {
        vibe::land(settings, spool, call, policy, err)
    } else {
        agy::land(settings, spool, call, policy, err)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, Value, json};

    fn payload(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn only_the_watchers_own_payload_skips_the_client_reader() {
        // X6a: the harness watcher files a watched agy or vibe turn itself.
        let nonce = "0123456789abcdef0123456789abcdef";
        let filed = payload(json!({"hook_event_name": "Stop", "generation_id": nonce}));
        assert!(super::watched(&filed) && !super::reads("agy", &filed));
        let native = payload(json!({"hookEventName": "Stop", "conversationId": "c"}));
        assert!(!super::watched(&native) && super::reads("agy", &native));
        let vibe = payload(json!({"hook_event_name": "post_agent", "generation_id": nonce}));
        assert!(super::reads("vibe", &vibe));
        let short = payload(json!({"hook_event_name": "Stop", "generation_id": "1"}));
        assert!(super::reads("vibe", &short));
    }
}
