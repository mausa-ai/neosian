//! A turn its store keeps failing on (an addition to DESIGN §40.54 items
//! 17.3, 17.4 and 17.6, after the turns of 2026-12-22 that a server
//! answered 500 to on every run). A 5xx, a lost answer and an unreadable
//! one make the whole destination wait, so one turn the store always fails
//! on would keep every other conversation of that store queued behind it.
//!
//! Each failure of a request of the turn's own is counted in its state
//! (`failed`, `failing_since`); nothing else is: not a store that cannot
//! be opened, a 429, a block, a pause, the run's cap, nor the attempt at a
//! blocked destination. A lander visits the conversations whose first
//! pending turn has failed after every other of the tree (`last`), so the
//! others land before it is tried again.
//!
//! A turn that has failed `TIMES` times, the first at least an hour ago,
//! is held `failing` only on proof that the store takes turns now: in the
//! run that met the failure a turn of another conversation landed at the
//! destination after the first failure, or the conversation's next pending
//! turn, tried once in its place, lands. Without that proof it stays
//! queued, however long: an outage, a full disk or a failing database
//! holds nothing. A held turn whose seal was in flight is marked
//! `may_be_stored`, as a turn whose seal went missing is (`seal.rs`).

use std::io;

use super::aside::opening;
use super::destination::stamp;
use super::draft::micros_z;
use super::files::{Part, entries};
use super::kept::{self, credentials};
use super::queue::Queue;
use super::rules::{Failed, Stop};
use super::run::Queued;
use super::state::{FAILING, Reason, State};
use super::turn::Here;
use crate::store::time::Stamp;

/// How often a turn fails before it may be held.
pub const TIMES: u32 = 5;
/// How long ago its first failure must be, in seconds.
pub const AN_HOUR: i64 = 3600;

/// A turn that has failed often and long enough to be held.
pub struct Due {
    /// What it is held with.
    pub reason: Reason,
    /// Whether this run landed another conversation's turn at the
    /// destination after the turn's first failure.
    pub proved: bool,
    /// The opening line the turn was read by.
    line: String,
}

/// `names` with the conversations whose first pending turn has failed
/// after every other, each group in the order given. The states are read
/// without the lock, as the lander reads them to choose whom to serve.
pub fn last(queue: &Queue, mut names: Vec<String>) -> Vec<String> {
    names.sort_by_cached_key(|id| {
        let directory = queue.pending_dir(id);
        let turns = entries(&directory).unwrap_or_default();
        let mut spans = turns.iter().filter(|(_, parts)| {
            let span = |(part, _): &(Part, _)| *part == Part::Span;
            parts.iter().any(span)
        });
        let first = spans
            .next()
            .map(|(n, _)| Queue::part(&directory, *n, "state"));
        first.is_some_and(|file| State::read(&file).is_ok_and(|state| state.failed > 0))
    });
    names
}

/// Counts in `state` a failure at `now` of a request of the turn's own
/// that `message` tells of; `landed` is when this run last began a
/// conversation that landed a turn at the destination. Answers the hold
/// once the turn has failed often and long enough.
pub fn count(
    state: &mut State,
    failed: Failed,
    message: &str,
    landed: Option<Stamp>,
    now: Stamp,
) -> Option<(Reason, bool)> {
    let since = state.failing_since.as_deref();
    let Some(since) = since.and_then(|since| Stamp::parse(since).ok()) else {
        (state.failed, state.failing_since) = (1, Some(micros_z(now)));
        return None;
    };
    state.failed = state.failed.saturating_add(1);
    if state.failed < TIMES || now.instant() - since.instant() < AN_HOUR * 1_000_000 {
        return None;
    }
    let last = match failed.0 {
        Some(status) => format!("status {status}, {message}"),
        None => message.to_string(),
    };
    let sealing = match state.sealing {
        true => "; its seal was sent, so the store may hold it already",
        false => "",
    };
    let message = format!(
        "the store failed on this turn {} times since {} while it took other turns{sealing}; \
         the last time: {last}",
        state.failed,
        micros_z(since)
    );
    let mut reason = Reason::answered(FAILING, failed.0, None, message);
    reason.may_be_stored = state.sealing;
    let proved = landed.is_some_and(|landed| landed.instant() >= since.instant());
    Some((reason, proved))
}

/// Counts the failure `stop` tells of, when it is one of the turn's own
/// requests, in `state`, and writes it while the turn on disk is still
/// the lander's (`ours`). The attempt at a blocked destination counts
/// nothing: its answer is about the destination.
pub fn note(
    state: &mut State,
    stop: &Stop,
    here: &Here,
    queued: &Queued,
    ours: bool,
) -> io::Result<Option<Due>> {
    let Stop::Wait {
        sent: Some(failed),
        message,
        ..
    } = stop
    else {
        return Ok(None);
    };
    if here.trial.is_some() || !ours {
        return Ok(None);
    }
    let now = stamp(here.cap.now());
    let due = count(state, *failed, message, here.landed, now);
    state.write(queued.file)?;
    Ok(due.map(|(reason, proved)| Due {
        reason: kept::reason(reason, &credentials(here.selection)),
        proved,
        line: queued.line.to_string(),
    }))
}

/// Holds pending turn `n` with `due`'s reason, and says so, unless a pause
/// removed the turn meanwhile.
pub fn hold(queue: &Queue, id: &str, n: u64, due: &Due) -> io::Result<bool> {
    let span = Queue::part(&queue.pending_dir(id), n, "jsonl");
    let ours = match opening(&span) {
        Ok(line) => line.as_deref() == Some(due.line.as_str()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(error),
    };
    if ours {
        queue.hold(id, n, &due.reason)?;
    }
    Ok(ours)
}
