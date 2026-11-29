//! Mistral Vibe's hooks as the recorder's events (A1c, measured on Vibe
//! 3.1.5). `session_start` asks for startup context. `pre_agent` opens the
//! turn with its prompt once per `turn_id`. `post_tool` fires only for a tool
//! that ran and carries its output or error; it is filed at once, once per
//! `tool_call_id`. `post_agent` gives a candidate a later hook may reject, so
//! it is only kept; the turn closes with its committed answer from the
//! session directory (`vibe_journal`) when `notification` (`turn_completed`)
//! or `session_end` shows it committed, or at the next `pre_agent`, which
//! drops a turn never shown committed. A payload with a `parent_session_id`
//! is a subagent's and is not recorded. The caller has checked consent and
//! pause and holds the session lock.

use super::vibe_journal;
use crate::conversation::Error;
use crate::conversation::message::falsy;
use crate::profile::model::Capture;
use crate::pyfmt::py_str;
use crate::record::land::{Landed, discard, land as file, only};
use crate::record::payload::{
    PROMPT_EVENT, Payload, Record, SESSION_START_EVENT, STOP_EVENT, TOOL_EVENT, reduce_payload,
};
use crate::record::settings::Settings;
use crate::record::spool::Spool;
use crate::store::fileio::atomic_write;
use crate::store::grammar::Actor;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const IGNORED: &str = "VibeCallback";
const SUBAGENT: &str = "VibeSubagent";
const GAP: &str = "neosian: this Vibe turn is not recorded";

fn text(payload: &Payload, key: &str) -> String {
    payload
        .get(key)
        .filter(|v| !falsy(v))
        .map_or_else(String::new, py_str)
}

/// The native payload in the recorder's vocabulary; the native keys stay
/// and `vibe_event` keeps the hook's own name.
pub fn payload(mut raw: Payload) -> Payload {
    let event = text(&raw, "hook_event_name");
    let subagent = raw.get("parent_session_id").is_some_and(|v| !v.is_null());
    let mapped = match event.as_str() {
        _ if subagent => SUBAGENT,
        "session_start" => SESSION_START_EVENT,
        "pre_agent" => PROMPT_EVENT,
        "post_tool" => TOOL_EVENT,
        // Kept or looked at by `land`, never closing a span by themselves.
        "post_agent" | "notification" | "session_end" => STOP_EVENT,
        _ => IGNORED,
    };
    let output = match raw.get("tool_output_text") {
        Some(Value::String(output)) => output.clone(),
        _ => raw.get("tool_output").map_or_else(String::new, py_str),
    };
    let response = match text(&raw, "tool_status").as_str() {
        "failure" => format!("error: {}", text(&raw, "tool_error")),
        _ => output,
    };
    let pairs = [
        ("vibe_event", json!(event)),
        ("hook_event_name", json!(mapped)),
        (
            "tool_use_id",
            raw.get("tool_call_id").cloned().unwrap_or_default(),
        ),
        ("tool_response", json!(response)),
        ("last_assistant_message", json!("")),
    ];
    for (key, value) in pairs {
        raw.insert(key.into(), value);
    }
    raw
}

/// The open turn: its id and prompt, the calls filed for it, the latest
/// candidate answer, and whether it has ended.
#[derive(Default, Serialize, Deserialize)]
struct Stage {
    turn: Option<String>,
    prompt: String,
    closed: bool,
    calls: Vec<String>,
    candidate: Option<String>,
}

fn load(path: &Path) -> Stage {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save(path: &Path, stage: &Stage) -> io::Result<()> {
    atomic_write(path, &serde_json::to_string(stage)?, false)
}

fn record_of(payload: &Payload, policy: Option<&Capture>) -> Option<Record> {
    match policy {
        Some(policy) => crate::profile::filter::record(payload, policy),
        None => reduce_payload(payload).1,
    }
}

fn gap(err: &mut dyn Write, reason: &str) -> Landed {
    let _ = writeln!(err, "{GAP}: {reason}");
    only("not_recorded")
}

/// `$VIBE_HOME`, resolved as Vibe resolves it, else `~/.vibe`.
fn vibe_home() -> io::Result<PathBuf> {
    let home = std::env::home_dir().ok_or_else(|| io::Error::other("no home directory"))?;
    Ok(
        match std::env::var("VIBE_HOME").ok().filter(|v| !v.is_empty()) {
            Some(value) => {
                let cwd = std::env::current_dir()?;
                crate::clients::context::absolute(
                    &cwd,
                    &crate::clients::context::expand(&value, &home),
                )
            }
            None => home.join(".vibe"),
        },
    )
}

/// One recorder call's place: the span's settings, spool and id, its writer,
/// the payload, the capture policy and the stage file.
struct Call<'a> {
    settings: &'a Settings,
    spool: &'a Spool,
    id: &'a str,
    actor: &'a Actor,
    payload: &'a Payload,
    policy: Option<&'a Capture>,
    path: PathBuf,
}

impl Call<'_> {
    fn file(&self, event: &str, payload: &Payload) -> Result<Landed, Error> {
        match record_of(payload, self.policy) {
            Some(record) => file(
                self.settings,
                self.spool,
                self.id,
                self.actor,
                event,
                &record,
            ),
            None => Ok(only("excluded")),
        }
    }

    /// The open turn closed with its committed answer once shown committed;
    /// `None` while it is not yet, and when no turn is open.
    fn close(&self, stage: &mut Stage, err: &mut dyn Write) -> Result<Option<Landed>, Error> {
        let Some(turn) = stage.turn.clone().filter(|_| !stage.closed) else {
            return Ok(None);
        };
        let native = text(self.payload, "session_id");
        let given = text(self.payload, "transcript_path");
        let shown = vibe_journal::committed(&vibe_home()?, &native, &given, &turn);
        let answer = match shown {
            Ok(None) => return Ok(None),
            Ok(Some(answer)) => answer,
            Err(reason) => {
                stage.closed = true;
                save(&self.path, stage)?;
                discard(self.settings, self.spool, self.id)?;
                return Ok(Some(gap(err, &reason)));
            }
        };
        stage.closed = true;
        save(&self.path, stage)?;
        let end = json!({"hook_event_name": STOP_EVENT, "session_id": native,
            "last_assistant_message": answer, "status": "completed"});
        self.file(STOP_EVENT, end.as_object().expect("an object"))
            .map(Some)
    }
}

/// One Vibe hook call (the span's id, the writer, the event and the payload).
pub fn land(
    settings: &Settings,
    spool: &Spool,
    (id, actor, event, payload): (&str, &Actor, &str, &Payload),
    policy: Option<&Capture>,
    err: &mut dyn Write,
) -> Result<Landed, Error> {
    let path = settings.spool.join(format!("{id}.vibe"));
    let call = Call {
        settings,
        spool,
        id,
        actor,
        payload,
        policy,
        path,
    };
    let mut stage = load(&call.path);
    let turn = text(payload, "turn_id");
    let open = stage.turn.is_some() && !stage.closed;
    match (event, text(payload, "vibe_event").as_str()) {
        (PROMPT_EVENT, _) => {
            if turn.is_empty() {
                return Ok(gap(err, "pre_agent named no turn_id"));
            }
            if stage.turn.as_deref() == Some(turn.as_str()) {
                return Ok(only("duplicate"));
            }
            // The earlier turn closes now if it is committed, else it is dropped.
            if open && call.close(&mut stage, err)?.is_none() {
                discard(settings, spool, id)?;
                let _ = writeln!(err, "{GAP}: the earlier turn was never shown committed");
            }
            if spool.file(id).try_exists()? {
                spool.clear(id)?;
            }
            stage = Stage {
                turn: Some(turn),
                prompt: text(payload, "prompt"),
                ..Stage::default()
            };
            save(&call.path, &stage)?;
            call.file(PROMPT_EVENT, payload)
        }
        (TOOL_EVENT, _) => {
            if !open {
                return Ok(gap(err, "a tool call came outside an open turn"));
            }
            let id = text(payload, "tool_use_id");
            if stage.calls.contains(&id) {
                return Ok(only("duplicate"));
            }
            stage.calls.push(id);
            save(&call.path, &stage)?;
            call.file(TOOL_EVENT, payload)
        }
        (STOP_EVENT, "post_agent") => {
            if !open || stage.turn.as_deref() != Some(turn.as_str()) {
                return Ok(only("ignored"));
            }
            stage.candidate = Some(text(payload, "response_text"));
            save(&call.path, &stage)?;
            Ok(only("candidate"))
        }
        (STOP_EVENT, "notification") if text(payload, "notification_type") == "turn_failed" => {
            if !open {
                return Ok(only("ignored"));
            }
            stage.closed = true;
            save(&call.path, &stage)?;
            discard(settings, spool, id)?;
            Ok(gap(err, "the turn failed"))
        }
        (STOP_EVENT, "notification") if text(payload, "notification_type") != "turn_completed" => {
            Ok(only("ignored"))
        }
        (STOP_EVENT, _) => Ok(call
            .close(&mut stage, err)?
            .unwrap_or_else(|| only(if open { "awaiting_commit" } else { "ignored" }))),
        _ => Ok(only("ignored")),
    }
}
