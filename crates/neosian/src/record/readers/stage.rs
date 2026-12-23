//! What the client readers keep between hook calls (A1d, review findings 3
//! and 7). A stage file beside the open span (`<id>.agy`, `<id>.vibe`) holds
//! only what the profile's capture filter let through, is charged to the keep
//! limit before it grows, and holds no content once its turn has ended. A
//! filing is marked done only after the recorder write succeeded; an
//! interrupted one is finished at the next callback by asking the open span
//! what it already holds, so nothing is filed twice.

use crate::conversation::message::falsy;
use crate::profile::model::Capture;
use crate::pyfmt::py_str;
use crate::record::landing::keep::{Arrival, admit, home_of};
use crate::record::payload::{Payload, Record, TOOL_EVENT, reduce_payload};
use crate::record::settings::Settings;
use crate::record::spool::{Spool, each};
use crate::store::fileio::atomic_write;
use crate::store::time::Stamp;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::io;
use std::path::{Path, PathBuf};

pub fn text(payload: &Payload, key: &str) -> String {
    payload
        .get(key)
        .filter(|v| !falsy(v))
        .map_or_else(String::new, py_str)
}

/// The record the recorder keeps of a payload: the profile's filter when
/// one applies, else the plain reduction, scrubbed before staging or spooling.
pub fn record_of(payload: &Payload, policy: Option<&Capture>) -> Option<Record> {
    let mut record = match policy {
        Some(policy) => crate::profile::filter::record(payload, policy),
        None => reduce_payload(payload).1,
    }?;
    crate::record::scrub::scrub_record(&mut record);
    Some(record)
}

/// A tool's output as the filter keeps it: scrubbed, or empty when the
/// profile keeps no tool output.
pub fn output_of(output: &str, policy: Option<&Capture>) -> String {
    let round = json!({"hook_event_name": TOOL_EVENT, "session_id": "-", "tool_response": output});
    let kept = record_of(round.as_object().expect("an object"), policy);
    kept.and_then(|r| r.get("response").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_default()
}

pub fn file(settings: &Settings, id: &str, client: &str) -> PathBuf {
    settings.spool.join(format!("{id}.{client}"))
}

/// An unreadable stage is no stage: the next first callback starts afresh.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Writes the stage once the keep limit admits what it adds; `false` when
/// the limit leaves no room for it (nothing is written then).
pub fn save<T: Serialize>(
    settings: &Settings,
    id: &str,
    path: &Path,
    stage: &T,
) -> io::Result<bool> {
    let text = serde_json::to_string(stage)?;
    let before = std::fs::metadata(path).map_or(0, |m| m.len());
    let grows = (text.len() as u64).saturating_sub(before);
    if grows > 0
        && let Some(home) = home_of(&settings.spool)
    {
        let arrival = Arrival {
            home: &home,
            tree: &settings.spool,
            id,
            prompt: false,
            bytes: grows,
        };
        if !admit(&arrival, Stamp::now())? {
            return Ok(false);
        }
    }
    atomic_write(path, &text, false)?;
    Ok(true)
}

/// Whether the open span already holds a record of `kind` (with this `id`,
/// for a tool round): an interrupted filing is finished, never repeated.
pub fn holds(spool: &Spool, id: &str, kind: &str, call: Option<&str>) -> io::Result<bool> {
    let span = spool.file(id);
    let text = match std::fs::read_to_string(&span) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    let mut found = false;
    each(&text, &span, |record| {
        found |= record.get("kind").and_then(Value::as_str) == Some(kind)
            && call.is_none_or(|c| record.get("id").and_then(Value::as_str) == Some(c));
    })?;
    Ok(found)
}
