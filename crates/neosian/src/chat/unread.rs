//! The line a session starts with when chats wait to be read. It counts;
//! names and words stay in the chats, which the agent reads as such.

use std::path::Path;

use serde::Deserialize;

use super::host::Result;
use super::machine;
use super::session::{Me, project};
use super::words::{fill, passage, say};
use crate::record::payload::{Payload, SESSION_START_EVENT};

/// A start does not wait longer than this for a slow host.
const SECONDS: u64 = 2;

fn waiting(home: &Path, me: &Me) -> Result<usize> {
    #[derive(Deserialize)]
    struct Row {
        unread: u64,
    }
    #[derive(Deserialize)]
    struct Listed {
        chats: Vec<Row>,
    }
    let machine = machine::signed_in(home, SECONDS)?;
    let found: Listed = machine.host.get(&me.asking("chats?limit=100"))?;
    Ok(found.chats.iter().filter(|chat| chat.unread > 0).count())
}

/// The line for a session start of `agent`, where this machine reads the
/// person's chats and some are unread for it. A host that does not answer
/// adds nothing.
pub fn line(payload: &Payload, agent: &str) -> Option<String> {
    let started = payload.get("hook_event_name")?.as_str()? == SESSION_START_EVENT;
    if !started || crate::harness::is_child() {
        return None;
    }
    let home = crate::profile::files::home().ok()?;
    if !machine::opened(&home) {
        return None;
    }
    let directory = payload.get("cwd").and_then(|at| at.as_str());
    let me = Me {
        agent: Some(agent.into()),
        project: directory.and_then(|at| project(Path::new(at))),
        session: None,
    };
    let count = match waiting(&home, &me).ok()? {
        0 => return None,
        1 => say("unread_one"),
        many => fill("unread_many", &[("count", &many.to_string())]),
    };
    Some(passage("unread", &[("count", &count)]))
}

/// The characters it takes from a start's context.
pub fn room(line: Option<&String>) -> usize {
    line.map_or(0, |line| crate::text::len(line) + 2)
}

/// Put it at the end of a start's context.
pub fn join(context: &mut Option<String>, line: Option<String>) {
    let Some(line) = line else { return };
    *context = Some(match context.take().filter(|text| !text.is_empty()) {
        Some(text) => format!("{text}\n\n{line}"),
        None => line,
    });
}
