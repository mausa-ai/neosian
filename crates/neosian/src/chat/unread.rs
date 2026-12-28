//! The line a session starts with when chats wait to be read. It counts;
//! names and words stay in the chats, which the agent reads as such.

use std::path::Path;

use super::session::{Me, project};
use super::words::{fill, passage, say};
use super::{machine, turn};
use crate::record::payload::{Payload, SESSION_START_EVENT};

/// The line for a session start of `agent`, where this machine reads the
/// person's chats and some are unread for it. A host that does not answer
/// adds nothing. `session` is what the context banner calls it.
pub fn line(payload: &Payload, agent: &str, session: &str) -> Option<String> {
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
        ..Me::default()
    };
    let me = me.noted(&home);
    let (rows, asked) = std::thread::scope(|scope| {
        let asked = scope.spawn(|| turn::asked(&home, &me).unwrap_or(0));
        let rows = turn::listed(&home, &me).unwrap_or_default();
        (rows, asked.join().unwrap_or(0))
    });
    turn::counted(&home, agent, session, &rows);
    let unread = rows.iter().filter(|row| row.unread > 0).count();
    let lines = [
        counted("unread", unread),
        // A question stays open when its message was read.
        counted("questions_wait", asked),
    ];
    let lines: Vec<String> = lines.into_iter().flatten().collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

fn counted(key: &str, count: usize) -> Option<String> {
    let count = match count {
        0 => return None,
        1 => say(&format!("{key}_one")),
        many => fill(&format!("{key}_many"), &[("count", &many.to_string())]),
    };
    Some(passage(key, &[("count", &count)]))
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
