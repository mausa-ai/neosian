//! The line a history tool adds when turns recorded on this machine have
//! not reached the store it reads (the T2 plan, slice B): a search that
//! finds nothing, or a recall that is refused, may be about a conversation
//! whose turns are still pending or held here, and only this machine can
//! say so. The stdio MCP server tells it; the HTTP server is not the
//! recording machine and tells nothing.
//!
//! The line is built from the fixed templates in
//! `assets/prompts/context.yaml` with only safe values filled in: counts,
//! a time read from a turn's own state, and conversation ids, which the
//! queue lists only when the id grammar takes them. What a server said is
//! never put here, where it would be an injection path (`notice.rs`).
//!
//! It reads what `neosian status` reads (`snapshot.rs`): metadata only, no
//! landing lock, nothing moved, sent or started, and a queue that cannot be
//! read tells nothing. Told are the turns bound for the destination this
//! server reads, and a profile's turns closed in another project when that
//! profile reads the same store and history scope from this home. A turn
//! pending for under `FRESH` seconds is being sent and is not told, unless
//! its destination waits, fails or is blocked.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::snapshot::{Place, Snapshot, take};
use super::state::{Destination, describe};
use super::usage::trees;
use crate::assets::{CONTEXT, folded, render};
use crate::profile::files::Endpoint;
use crate::profile::resolve::{Resolved, selected};
use crate::remote::selection::Selection;
use crate::store::time::Stamp;

/// A pending turn closed less than this many seconds ago is being sent.
const FRESH: i64 = 30;
/// The most conversations the line names.
const MOST: usize = 3;

/// The store and history scope a profile reads: its history source's
/// endpoint, then the scope and what narrows it.
type Read = (Endpoint, String, Option<String>, Vec<String>);

/// What a server reads, as the queue names it.
pub struct Reads {
    home: PathBuf,
    own: Destination,
    /// A profile's store and history scope.
    read: Option<Read>,
}

fn read(resolved: &Resolved) -> Option<Read> {
    let history = resolved.profile.history.as_ref()?;
    let endpoint = resolved.bindings.get(&history.source)?.endpoint.clone();
    let (prefix, conversations) = (history.prefix.clone(), history.conversations.clone());
    Some((endpoint, history.scope.clone(), prefix, conversations))
}

fn template(key: &str) -> String {
    folded(CONTEXT, key).expect("context.yaml carries the unlanded line")
}

/// A stored time as `2026-11-21 14:03 UTC`.
fn when(at: Stamp) -> String {
    let minutes = at.utc().minutes();
    format!(
        "{} UTC",
        minutes.trim_end_matches('Z').replacen('T', " ", 1)
    )
}

impl Reads {
    /// What a server over `selection` reads, in the neosian home; `None`
    /// for a profile without history, or when no home can be named.
    pub fn of(selection: &Selection) -> Option<Self> {
        let (home, read) = match selection {
            Selection::Profile(resolved) => (resolved.home.clone(), Some(read(resolved)?)),
            _ => (crate::home::home().ok()?, None),
        };
        Some(Self {
            home,
            own: describe(selection),
            read,
        })
    }

    #[cfg(test)]
    pub fn direct(home: &Path, own: Destination) -> Self {
        Self {
            home: home.to_path_buf(),
            own,
            read: None,
        }
    }

    /// Whether this server's answers would hold a turn bound for `destination`.
    fn holds(&self, destination: &Destination) -> bool {
        if *destination == self.own {
            return true;
        }
        let (Some(mine), Destination::Profile { name, project, .. }) = (&self.read, destination)
        else {
            return false;
        };
        let Ok(Some(other)) = selected(Some(name), Path::new(project)) else {
            return false;
        };
        let same_home = match (fs::canonicalize(&other.home), fs::canonicalize(&self.home)) {
            (Ok(theirs), Ok(ours)) => theirs == ours,
            _ => false,
        };
        same_home && read(&other).as_ref() == Some(mine)
    }

    /// The line at `now`, or `None` when nothing this server reads waits.
    pub fn line(&self, now: Stamp) -> Option<String> {
        let trees = trees(&self.home, &self.home.join("spool"));
        told(&take(&self.home, &trees, None, None), now, |destination| {
            self.holds(destination)
        })
    }
}

/// Whether `place`'s destination answers as usual: no block, no run of
/// failures and no wait still ahead.
fn quiet(place: &Place, now: Stamp) -> bool {
    place.record.as_ref().is_none_or(|record| {
        let waits = record.wait_until.as_deref().is_some_and(|until| {
            Stamp::parse(until).is_ok_and(|until| until.instant() > now.instant())
        });
        record.block.is_none() && record.failing_since.is_none() && !waits
    })
}

/// The conversation id and close time in a snapshot turn's name,
/// `<conversation id>/<n>@<closed_at>`.
fn named(name: &str) -> Option<(&str, Option<Stamp>)> {
    let (turn, closed) = name.rsplit_once('@')?;
    let (id, _) = turn.rsplit_once('/')?;
    Some((id, Stamp::parse(closed).ok()))
}

/// The line for the places of `snapshot` that `holds` takes.
fn told(snapshot: &Snapshot, now: Stamp, holds: impl Fn(&Destination) -> bool) -> Option<String> {
    let (mut waiting, mut held) = (0_u64, 0_u64);
    let mut oldest: Option<Stamp> = None;
    let mut newest: BTreeMap<&str, i64> = BTreeMap::new();
    for place in &snapshot.places {
        if !place.destination.as_ref().is_some_and(&holds) {
            continue;
        }
        let quiet = quiet(place, now);
        let pending = place.pending.iter().map(|turn| (turn, false));
        for (turn, is_held) in pending.chain(place.held.iter().map(|turn| (turn, true))) {
            let Some((id, closed)) = named(&turn.name) else {
                continue;
            };
            let age = closed.map(|closed| now.instant() - closed.instant());
            if !is_held && quiet && age.is_some_and(|age| (0..FRESH * 1_000_000).contains(&age)) {
                continue;
            }
            *(if is_held { &mut held } else { &mut waiting }) += 1;
            if let Some(closed) = closed {
                let earlier = oldest.is_none_or(|old| closed.instant() < old.instant());
                oldest = if earlier { Some(closed) } else { oldest };
            }
            let at = closed.map_or(i64::MIN, Stamp::instant);
            let seen = newest.entry(id).or_insert(at);
            *seen = (*seen).max(at);
        }
    }
    if waiting + held == 0 {
        return None;
    }
    let mut ids: Vec<(&str, i64)> = newest.into_iter().collect();
    ids.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let ids: Vec<String> = ids
        .iter()
        .take(MOST)
        .map(|(id, _)| render(&template("unlanded_id"), &[("id", id)]))
        .collect();
    let turns = match waiting + held {
        1 => template("unlanded_turn"),
        n => render(&template("unlanded_turns"), &[("count", &n.to_string())]),
    };
    let since = oldest.map_or_else(|| template("unlanded_since_unknown"), when);
    Some(render(
        &template("unlanded"),
        &[
            ("turns", &turns),
            ("waiting", &waiting.to_string()),
            ("held", &held.to_string()),
            ("since", &since),
            ("ids", &ids.join(", ")),
        ],
    ))
}
