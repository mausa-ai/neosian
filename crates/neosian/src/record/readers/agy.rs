//! Antigravity CLI's hooks as the recorder's events (A1b, measured on agy
//! 1.5.15). `SessionStart` asks for startup context only. The first
//! `PreInvocation` of a generation (`invocationNum` 0) opens the turn with
//! `lastUserInput`, and its `initialNumSteps` is the generation's identity:
//! a repeated callback opens nothing, and the same text in a later turn is a
//! new turn. `PostToolUse` stages its call. A terminal `Stop` (no tool call,
//! fully idle, no continuation, no error) reads this turn's transcript window
//! (`agy_window`), files each staged call with its real output in callback
//! order and then the answer, through the recorder's own landing. A turn
//! whose window does not verify records nothing and says so on stderr; no
//! part of it is carried into the next turn. The staging file beside the span
//! is written under the session lock, and the caller has already checked
//! capture consent and pause, so no transcript is opened before that.

use super::agy_window::{self, Call};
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

/// A callback the recorder does not track (a later `PreInvocation`,
/// `PreToolUse`, `PostInvocation`).
const IGNORED: &str = "AgyCallback";
const GAP: &str = "neosian: this Antigravity turn is not recorded";

fn text(payload: &Payload, key: &str) -> String {
    payload
        .get(key)
        .filter(|v| !falsy(v))
        .map_or_else(String::new, py_str)
}

/// The native payload in the recorder's vocabulary; the native keys stay.
pub fn payload(mut raw: Payload) -> Payload {
    let event = text(&raw, "hookEventName");
    let first = raw.get("invocationNum").and_then(Value::as_u64) == Some(0);
    let mapped = match event.as_str() {
        "SessionStart" => SESSION_START_EVENT,
        "PreInvocation" if first => PROMPT_EVENT,
        "PostToolUse" => TOOL_EVENT,
        "Stop" => STOP_EVENT,
        _ => IGNORED,
    };
    let call = raw.get("toolCall").cloned().unwrap_or(Value::Null);
    let pairs = [
        ("session_id", raw.get("conversationId").cloned()),
        ("hook_event_name", Some(json!(mapped))),
        ("prompt", Some(json!(text(&raw, "lastUserInput")))),
        ("tool_use_id", call.get("id").cloned()),
        ("tool_name", call.get("name").cloned()),
        ("tool_input", call.get("args").cloned()),
        ("tool_response", Some(json!(""))),
        ("last_assistant_message", Some(json!(""))),
    ];
    for (key, value) in pairs {
        raw.insert(key.into(), value.unwrap_or(Value::Null));
    }
    raw
}

/// The session's project: the payload's absolute working directory (the
/// hook itself runs in the configuration directory), else its one
/// workspace, else `/`.
pub fn project(payload: &Payload) -> PathBuf {
    let cwd = payload
        .get("cwd")
        .and_then(Value::as_str)
        .map(PathBuf::from);
    let workspaces = payload.get("workspacePaths").and_then(Value::as_array);
    let single = workspaces
        .filter(|w| w.len() == 1)
        .and_then(|w| w[0].as_str())
        .map(PathBuf::from);
    [cwd, single]
        .into_iter()
        .flatten()
        .find(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// The open generation: its watermark, prompt, staged calls, and whether a
/// Stop has ended it (a repeated Stop files nothing).
#[derive(Default, Serialize, Deserialize)]
struct Stage {
    generation: Option<u64>,
    prompt: String,
    closed: bool,
    calls: Vec<Call>,
}

fn stage_file(settings: &Settings, id: &str) -> PathBuf {
    settings.spool.join(format!("{id}.agy"))
}

/// An unreadable stage is no stage: the next first call starts afresh.
fn load(path: &Path) -> Stage {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save(path: &Path, stage: &Stage) -> io::Result<()> {
    atomic_write(path, &serde_json::to_string(stage)?, false)
}

/// The record the recorder keeps of a payload: the profile's filter when
/// one applies, else the plain reduction.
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

/// One Antigravity hook call (the span's id, the writer, the event and the
/// payload), under the session lock.
pub fn land(
    settings: &Settings,
    spool: &Spool,
    (id, actor, event, payload): (&str, &Actor, &str, &Payload),
    policy: Option<&Capture>,
    err: &mut dyn Write,
) -> Result<Landed, Error> {
    let path = stage_file(settings, id);
    let mut stage = load(&path);
    match event {
        PROMPT_EVENT => {
            let count = payload.get("initialNumSteps").and_then(Value::as_u64);
            let Some(generation) = count.filter(|n| *n > 0) else {
                return Ok(gap(err, "the first model call names no step count"));
            };
            if stage.generation == Some(generation) {
                return Ok(only("duplicate"));
            }
            // An open span is an earlier turn that never completed.
            if spool.file(id).try_exists()? {
                spool.clear(id)?;
                let _ = writeln!(err, "{GAP}: the earlier turn did not complete");
            }
            stage = Stage {
                generation: Some(generation),
                prompt: text(payload, "prompt"),
                ..Stage::default()
            };
            save(&path, &stage)?;
            match record_of(payload, policy) {
                Some(record) => file(settings, spool, id, actor, PROMPT_EVENT, &record),
                None => Ok(only("excluded")),
            }
        }
        TOOL_EVENT => {
            if stage.generation.is_none() || stage.closed {
                return Ok(gap(err, "a tool call came outside an open turn"));
            }
            let call = Call {
                id: text(payload, "tool_use_id"),
                name: text(payload, "tool_name"),
                args: payload.get("tool_input").cloned().unwrap_or(Value::Null),
                step: payload
                    .get("stepIdx")
                    .and_then(Value::as_u64)
                    .unwrap_or(u64::MAX),
                error: text(payload, "error"),
            };
            if !stage.calls.contains(&call) {
                stage.calls.push(call);
                save(&path, &stage)?;
            }
            Ok(only("staged"))
        }
        STOP_EVENT => stop(
            settings,
            spool,
            (id, actor),
            payload,
            policy,
            &path,
            stage,
            err,
        ),
        _ => Ok(only("ignored")),
    }
}

/// Why this Stop does not end the turn, when it does not.
fn not_terminal(payload: &Payload) -> Option<String> {
    let reason = text(payload, "terminationReason");
    if payload.get("continuationActive") != Some(&json!(false)) {
        return Some("a Stop hook continued this turn".into());
    }
    if reason != "NO_TOOL_CALL" {
        return Some(format!("it ended with {reason:?}, not a completed answer"));
    }
    if payload.get("fullyIdle") != Some(&json!(true)) {
        return Some("background work was still running at its stop".into());
    }
    let error = text(payload, "error");
    (!error.is_empty()).then(|| format!("it stopped on an error: {error}"))
}

#[allow(clippy::too_many_arguments)]
fn stop(
    settings: &Settings,
    spool: &Spool,
    (id, actor): (&str, &Actor),
    payload: &Payload,
    policy: Option<&Capture>,
    path: &Path,
    mut stage: Stage,
    err: &mut dyn Write,
) -> Result<Landed, Error> {
    let Some(generation) = stage.generation.filter(|_| !stage.closed) else {
        return Ok(only("duplicate"));
    };
    let native = text(payload, "session_id");
    let home = std::env::home_dir().ok_or_else(|| io::Error::other("no home directory"))?;
    let read = match not_terminal(payload) {
        Some(why) => Err(why),
        None => agy_window::read(
            &home,
            &native,
            &text(payload, "transcriptPath"),
            generation - 1,
            &stage.prompt,
            &stage.calls,
        ),
    };
    // Ended once: a repeated Stop files nothing, and the next turn starts clean.
    stage.closed = true;
    save(path, &stage)?;
    let turn = match read {
        Ok(turn) => turn,
        Err(reason) => {
            discard(settings, spool, id)?;
            return Ok(gap(err, &reason));
        }
    };
    for (call, output) in stage.calls.iter().zip(turn.outputs) {
        let round = json!({"hook_event_name": TOOL_EVENT, "session_id": native,
            "tool_use_id": call.id, "tool_name": call.name, "tool_input": call.args,
            "tool_response": output});
        if let Some(record) = record_of(round.as_object().expect("object"), policy) {
            file(settings, spool, id, actor, TOOL_EVENT, &record)?;
        }
    }
    let end = json!({"hook_event_name": STOP_EVENT, "session_id": native,
        "last_assistant_message": turn.answer, "status": "completed"});
    let record = record_of(end.as_object().expect("object"), policy)
        .ok_or_else(|| io::Error::other("a stop always reduces"))?;
    file(settings, spool, id, actor, STOP_EVENT, &record)
}
