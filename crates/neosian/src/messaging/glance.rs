//! What a session with a profile hears of reminders and messages by itself:
//! at its start all that is due, at a prompt what became due since, each once
//! in a session. Its store may be a server, so a prompt asks only when a kept
//! file says that something is due, when this machine changed a message, or
//! every few minutes, and never waits long for the answer.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use super::delivery::frame;
use super::mailbox::{Mailbox, Seen};
use super::shown::pick;
use super::types::{Audience, Delivery, InboxMessage};
use crate::assets::{MESSAGES, quoted, render};
use crate::chat::turn::{Told, moment};
use crate::conversation::Error;
use crate::memory::mounts::Mount;
use crate::profile::resolve::Resolved;
use crate::record::payload::Payload;
use crate::state::State;
use crate::store::fileio::{atomic_write, private_mkdir};

/// Milliseconds after which a prompt asks again what other machines left,
/// and for which a store that did not answer is left alone.
const STALE: u64 = 300_000;
/// Between two looks for the frame that rides every request of OpenCode.
const OFTEN: u64 = 60_000;
/// The longest a prompt waits for the store.
const QUICK: Duration = Duration::from_secs(2);

/// An open message this session may hear of, and from when.
#[derive(Clone, Deserialize, Serialize)]
struct Coming {
    key: String,
    at: u64,
    wake: bool,
    /// For an agent, and not for the person or without saying.
    #[serde(default)]
    agent: bool,
}

/// What is kept for one session.
#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Kept {
    looked: u64,
    failed: bool,
    coming: Vec<Coming>,
    told: BTreeSet<String>,
    /// What OpenCode's requests carry until the next look.
    frame: String,
    /// Something else than the person started this turn: they may not be there.
    away: bool,
}

/// What a look found: what is unread now, what this session works on, and when
/// each becomes due.
#[derive(Default)]
struct Found {
    unread: Vec<InboxMessage>,
    mine: Vec<InboxMessage>,
    coming: Vec<Coming>,
}

fn millis(at: SystemTime) -> u64 {
    let since = at.duration_since(SystemTime::UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis() as u64)
}

fn say(key: &str) -> String {
    quoted(MESSAGES, key).unwrap_or_else(|| panic!("messages.yaml carries {key}"))
}

fn at(home: &Path, name: &str) -> PathBuf {
    home.join("reminders").join(name)
}

/// Whether the person turned the showing off on this machine.
pub fn muted(home: &Path) -> bool {
    at(home, "muted").exists()
}

/// Turn it off or on again; what is due stays listed.
pub fn mute(home: &Path, off: bool) -> std::io::Result<()> {
    let path = at(home, "muted");
    if off {
        private_mkdir(&home.join("reminders"))?;
        return atomic_write(&path, "", true);
    }
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// This machine wrote a message: every session here looks at its next prompt.
pub fn changed(home: &Path) {
    if private_mkdir(&home.join("reminders")).is_ok() {
        let _ = atomic_write(&at(home, "changed"), "", true);
    }
}

fn key(item: &InboxMessage) -> String {
    format!("{}#{}", item.id, item.occurrence)
}

impl Kept {
    fn file(home: &Path, session: &str) -> PathBuf {
        let name = crate::clients::receipt::sha256(session.as_bytes());
        at(home, "sessions").join(format!("{name}.json"))
    }

    fn of(home: &Path, session: &str) -> Self {
        let text = std::fs::read_to_string(Self::file(home, session)).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    fn save(&self, home: &Path, session: &str) -> bool {
        let text = serde_json::to_string(self).expect("plain data");
        crate::chat::closed::keep(&Self::file(home, session), &text)
    }

    /// Whether what is kept may be missing something.
    fn stale(&self, home: &Path, now: u64) -> bool {
        let wrote = std::fs::metadata(at(home, "changed")).and_then(|meta| meta.modified());
        now >= self.looked + STALE || wrote.is_ok_and(|wrote| millis(wrote) >= self.looked)
    }

    /// Whether the store that did not answer is still left alone.
    fn waits(&self, now: u64) -> bool {
        self.failed && now < self.looked + STALE
    }

    fn due(&self, now: u64, fits: impl Fn(&Coming) -> bool) -> bool {
        self.coming.iter().any(|one| one.at <= now && fits(one))
    }

    /// Take a look's answer, and hand over what is unread. A look that
    /// failed leaves what was known.
    fn take(&mut self, found: Result<Found, Error>) -> Option<Found> {
        self.failed = found.is_err();
        let mut found = found.ok()?;
        let coming = std::mem::take(&mut found.coming);
        self.told
            .retain(|told| coming.iter().any(|one| one.key == *told));
        self.coming = coming;
        // In a turn the person did not start, only what an agent can do alone.
        let fits = |item: &InboxMessage| !self.away || item.audience == Some(Audience::Agent);
        found.unread.retain(fits);
        Some(found)
    }
}

/// Every open message the session may read: what is unread now, and when each
/// is due.
fn read(
    store: &dyn State,
    mounts: &[Mount],
    home: &Path,
    session: Option<&str>,
) -> Result<Found, Error> {
    let mailbox = Mailbox::of_mounts(store, mounts, session);
    let path = at(home, "read.json");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let before: BTreeMap<String, Seen> = serde_json::from_str(&text).unwrap_or_default();
    let mut seen = before.clone();
    let open = mailbox.open(&mut seen)?;
    if seen != before && private_mkdir(&home.join("reminders")).is_ok() {
        let text = serde_json::to_string(&seen).expect("plain data");
        let _ = atomic_write(&path, &text, true);
    }
    let now = mailbox.now();
    let coming = open.iter().filter_map(|item| {
        let next = item.repeat.as_ref().and_then(|repeat| repeat.next());
        let at = match (item.claim_until, item.read_at) {
            // Someone works on it; it is open again when the claim lapses.
            (Some(until), _) if item.owner.is_some() => until,
            (_, Some(_)) => next?,
            _ => item.due_at,
        };
        let wake = item.delivery == Delivery::Wake && !item.wake_accepted;
        let at = u64::try_from(at.instant() / 1000).unwrap_or(0);
        Some(Coming {
            key: key(item),
            at,
            wake,
            agent: item.audience == Some(Audience::Agent),
        })
    });
    let coming = coming.collect();
    let holds = |item: &InboxMessage| session.is_some() && item.owner.as_deref() == session;
    let (mine, rest): (Vec<_>, Vec<_>) = open
        .into_iter()
        .filter(|item| item.unread(now) || item.claimed(now))
        .partition(|item| item.claimed(now) && holds(item));
    let unread = rest.into_iter().filter(|item| item.unread(now)).collect();
    Ok(Found {
        unread,
        mine,
        coming,
    })
}

/// The mounts a session may write to. A project it only reads has its own
/// sessions for what is due there, and nothing could be marked as done here.
fn own(mut mounts: Vec<Mount>) -> Vec<Mount> {
    mounts.retain(|mount| !mount.read_only);
    mounts
}

fn look(selected: &Resolved, session: &str) -> Result<Found, Error> {
    let here = |scope: &str| {
        let mount = selected.profile.mounts.iter().find(|m| m.scope == scope);
        mount.is_some_and(|mount| !selected.absent(&mount.source))
    };
    let mut mounts = own(selected.mounts().map_err(Error::Value)?);
    mounts.retain(|mount| here(&mount.scope));
    if mounts.is_empty() {
        return Ok(Found::default());
    }
    let store = selected.open_mounts()?;
    read(store.as_ref(), &mounts, &selected.home, Some(session))
}

/// The same, given up when the store takes too long.
fn soon(selected: &Resolved, session: &str) -> Result<Found, Error> {
    let (tell, told) = mpsc::channel();
    let (selected, session) = (selected.clone(), session.to_owned());
    std::thread::spawn(move || {
        let _ = tell.send(look(&selected, &session));
    });
    told.recv_timeout(QUICK)
        .unwrap_or_else(|_| Err(Error::Value("the store did not answer in time".into())))
}

fn off(home: &Path) -> bool {
    crate::harness::is_child() || muted(home)
}

/// What a session's start says is due: everything unread, told before or not,
/// and a line when it could not be read.
pub fn started(selected: &Resolved, session: &str) -> Option<String> {
    let home = &selected.home;
    if off(home) {
        return None;
    }
    let mut kept = Kept::of(home, session);
    kept.looked = millis(SystemTime::now());
    let text = match &kept.take(look(selected, session)) {
        None => Some(say("unreadable")),
        Some(found) => {
            kept.told.extend(found.unread.iter().map(key));
            let picked = pick(home, &found.unread, Some(session));
            frame(picked, &found.mine, session)
        }
    };
    kept.save(home, session);
    text
}

/// The same for a client without hooks, in what it reads when it connects.
pub fn connected(store: &dyn State, mounts: &[Mount]) -> Option<String> {
    let home = home().filter(|home| !off(home))?;
    let found = read(store, &own(mounts.to_vec()), &home, None).ok()?;
    frame(pick(&home, &found.unread, None), &[], "unbound")
}

/// Whether a chat notice or the end of a background task is this prompt, and not
/// the person. A client may put a line of its own before it.
fn noticed(payload: &Payload) -> bool {
    let prompt = payload.get("prompt").and_then(|prompt| prompt.as_str());
    let mut lines = prompt.unwrap_or_default().lines().take(2);
    lines.any(|line| line.starts_with("[neosian chat]") || line.starts_with("<task-notification>"))
}

/// What the hook call of `payload` tells `session` of what became due.
pub fn told(selected: &Resolved, payload: &Payload, agent: &str, session: &str) -> Option<Told> {
    let prompt = moment(payload, agent)?;
    let home = &selected.home;
    let (mut kept, now) = (Kept::of(home, session), millis(SystemTime::now()));
    if prompt && kept.away != noticed(payload) {
        kept.away = !kept.away;
        kept.save(home, session);
    }
    // Cursor takes nothing at a prompt, so its tool calls ask instead.
    let asks = (prompt || agent == "cursor") && kept.stale(home, now);
    let fits = |one: &Coming| !kept.told.contains(&one.key) && (one.agent || !kept.away);
    let due = kept.due(now, fits);
    if !(asks || due) || kept.waits(now) || off(home) {
        return None;
    }
    // Noted before the store is asked, so that parallel tools ask once.
    kept.looked = now;
    if !kept.save(home, session) {
        return None;
    }
    let found = kept.take(soon(selected, session)).unwrap_or_default();
    let news: Vec<InboxMessage> = found
        .unread
        .into_iter()
        .filter(|item| !kept.told.contains(&key(item)))
        .collect();
    // Those only counted are told too: the next prompt has no queue.
    kept.told.extend(news.iter().map(key));
    if !kept.save(home, session) {
        return None;
    }
    let picked = pick(home, &news, Some(session));
    let count = picked.0.len() + picked.1;
    frame(picked, &[], session).map(|text| Told {
        text,
        screen: match count {
            1 => say("screen_one"),
            _ => render(&say("screen_many"), &[("count", &count.to_string())]),
        },
    })
}

/// The unread part of the frame every request of OpenCode carries: it stays
/// while something is unread, and is read again about once a minute.
pub fn riding(selected: &Resolved, session: &str) -> String {
    let home = &selected.home;
    let (mut kept, now) = (Kept::of(home, session), millis(SystemTime::now()));
    if off(home) {
        return String::new();
    }
    let due = kept.due(now, |_| true) && now >= kept.looked + OFTEN;
    let fresh = kept.due(now, |one| one.at > kept.looked);
    if (due || fresh || kept.stale(home, now)) && !kept.waits(now) {
        kept.looked = now;
        if let Some(found) = kept.take(soon(selected, session)) {
            let picked = pick(home, &found.unread, Some(session));
            kept.frame = frame(picked, &[], session).unwrap_or_default();
        }
        kept.save(home, session);
    }
    kept.frame
}

/// Whether a poll of Pi's or OpenCode's receiver may find a wake to deliver.
pub fn wakes(selected: &Resolved, session: &str) -> bool {
    let home = &selected.home;
    let (mut kept, now) = (Kept::of(home, session), millis(SystemTime::now()));
    let ask = kept.due(now, |one| one.wake) || kept.stale(home, now);
    if !ask || kept.waits(now) || off(home) {
        return false;
    }
    kept.looked = now;
    let found = kept.take(soon(selected, session)).is_some();
    kept.save(home, session);
    found && kept.due(now, |one| one.wake)
}

/// Whether the person may be missing from the turn of `session`.
pub fn away(home: &Path, session: &str) -> bool {
    Kept::of(home, session).away
}

/// The sentence for a sender on a machine that shows nothing by itself.
pub fn silent(home: &Path) -> Option<String> {
    muted(home).then(|| say("muted"))
}

/// The home of a profile's sessions, for a caller that has only its store.
pub fn home() -> Option<PathBuf> {
    crate::profile::files::home().ok()
}
