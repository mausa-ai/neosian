//! The line a session starts with when chats wait to be read. It counts;
//! names and words stay in the chats, which the agent reads as such.

use std::path::Path;

use super::board::State;
use super::service::within;
use super::session::{Me, project};
use super::show::at;
use super::words::{board as words, fill, passage, say};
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
    let (rows, asked, board) = std::thread::scope(|scope| {
        let board = scope.spawn(|| board(&home, &me));
        let asked = scope.spawn(|| turn::asked(&home, &me).unwrap_or(0));
        let rows = turn::listed(&home, &me).unwrap_or_default();
        let asked = asked.join().unwrap_or(0);
        (rows, asked, board.join().unwrap_or(None))
    });
    turn::counted(&home, agent, session, &rows);
    let unread = rows.iter().filter(|row| row.unread > 0).count();
    let lines = [
        counted("unread", unread),
        // A question stays open when its message was read.
        counted("questions_wait", asked),
        board,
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

/// What the board of the project here asks of this agent when a session
/// starts: how much it holds and how much is free. It counts; what stands on
/// the board is read there.
fn board(home: &Path, me: &Me) -> Option<String> {
    let line = within(home, me, turn::QUICK, |chats| {
        let mine = chats.writer();
        let (mut held, mut free, mut last) = (0, 0, String::new());
        for one in chats.boards_here()? {
            let board = chats.hold(one.chat)?.board;
            for task in &board.tasks {
                let own = task.holder.as_ref().is_some_and(|one| one.same(&mine));
                free += usize::from(task.state == State::Free && !board.waits(task));
                if own && task.state == State::Held && mine.card.is_some() {
                    held += 1;
                    let sign = task.sign.as_ref().map(|sign| sign.at.clone());
                    last = last.max(sign.unwrap_or_default());
                }
            }
        }
        let tasks = |count: usize| match count {
            1 => words::say("start_tasks_one"),
            _ => words::fill("start_tasks_many", &[("count", &count.to_string())]),
        };
        let last = at(&last);
        let holds = [("count", &*tasks(held)), ("at", &last)];
        let parts = [
            (held > 0).then(|| words::fill("start_hold", &holds)),
            (free > 0).then(|| words::fill("start_free", &[("count", &tasks(free))])),
        ];
        let parts: Vec<String> = parts.into_iter().flatten().collect();
        let what = parts.join("; ");
        Ok((!parts.is_empty()).then(|| words::fill("start_line", &[("what", &what)])))
    });
    line.ok().flatten()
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
