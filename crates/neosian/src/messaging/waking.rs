//! Starting a turn in an open, idle session for a reminder an agent can do
//! alone. The listener beside the session does it, or the extension of Pi and
//! OpenCode, and the host takes no part: a reminder is reserved over the version
//! that was read, so one session on all machines gets it. Off until the person
//! turns it on for this machine.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::glance;
use super::mailbox::{LIST_LIMIT, ListStatus, Mailbox, Receipt};
use super::standing::{REMINDER, Standing, millis};
use super::types::{Action, Audience, Delivery, InboxMessage, RESERVATION_SECONDS};
use super::writes::{Send, Update};
use crate::assets::{MESSAGES, block, quoted, render};
use crate::chat::turn::Told;
use crate::conversation::Error;
use crate::profile::resolve::Resolved;
use crate::record::payload::Payload;
use crate::store::grammar::Actor;
pub use ledger::running;
use ledger::{DAILY, Turn, Woken};
pub use switch::{Switch, account, refused};

mod ledger;
mod switch;

/// The clients whose listener wakes them and whose prompt hook confirms it.
const CLIENTS: [&str; 2] = ["claude-code", "codex"];
/// Between two looks, and after one that found a reason to wait.
const LOOK: Duration = Duration::from_secs(5);
const LATER: Duration = Duration::from_secs(60);
/// Seconds after the person last wrote in a session until it is left alone: they
/// may be away, and its context would have to be read anew.
const IDLE: u64 = 4 * 3600;
/// Milliseconds a woken turn may take before the person hears of it: this much,
/// and longer while a session holds a claim, up to the longest.
const TURN: u64 = 1_800_000;
pub const LONGEST: u64 = 4 * TURN;

fn say(key: &str) -> String {
    quoted(MESSAGES, key).unwrap_or_else(|| panic!("messages.yaml carries {key}"))
}

fn blank(occurrence: i64) -> Update<'static> {
    Update {
        occurrence,
        token: None,
        outcome: None,
        due_at: None,
        delay_seconds: None,
    }
}

/// How many seconds a session has been idle, if a turn may be started in it now.
/// One that the person has not written in yet says nothing about how it asks.
fn idle(home: &Path, session: &str) -> Option<u64> {
    let (switch, standing) = (Switch::of(home), Standing::of(home, session));
    let idle = millis().saturating_sub(standing.used) / 1000;
    let written = millis().saturating_sub(standing.person) / 1000 <= IDLE;
    let ready = standing.used > 0 && Standing::ended(home, session) && written;
    let fits = ready && switch.admits(&standing.mode) && !glance::muted(home);
    (fits && Woken::of(home).admits(millis())).then_some(idle)
}

/// Whether a poll of Pi's or OpenCode's receiver may find a turn to start.
pub fn polled(selected: &Resolved, session: &str, agent: &str) -> bool {
    follow(selected, session, agent);
    idle(&selected.home, session).is_some() && wakes(selected, session)
}

fn wakes(selected: &Resolved, session: &str) -> bool {
    let woken = Woken::of(&selected.home);
    glance::wakes(selected, session, |id| woken.tries(id, millis()) < DAILY)
}

/// Reserve a reminder for the session of `mailbox`, if this machine may start
/// another turn and nobody was faster.
pub fn take(home: &Path, mailbox: &Mailbox, item: &InboxMessage) -> Result<Option<Receipt>, Error> {
    if !Woken::begin(home, item) {
        return Ok(None);
    }
    let update = blank(item.occurrence);
    let reserved = mailbox.update(&item.scope, &item.id, Action::Reserve, &update);
    if reserved.is_err() {
        Woken::end(home, &item.id);
    }
    match reserved {
        Ok(receipt) => Ok(Some(receipt)),
        Err(Error::Value(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// What the extension of Pi or OpenCode reports of a reminder it was given.
pub fn delivered(home: &Path, id: &str, accepted: bool) {
    match accepted {
        true => _ = Woken::confirm(home, id),
        false => Woken::end(home, id),
    }
}

/// The watch of one listener for reminders that may start a turn.
pub struct Watch {
    home: PathBuf,
    session: String,
    agent: String,
    directory: PathBuf,
    next: Instant,
    /// Since when this listener has seen a reminder at a version, on its own
    /// clock: two machines' clocks are never compared.
    seen: HashMap<String, (u64, Instant)>,
    /// The last one it reserved.
    given: Option<InboxMessage>,
}

/// What the client starts a turn with.
pub struct Wake {
    pub id: String,
    pub text: String,
}

/// How long a listener lets others go first: the session used last is quickest,
/// and nobody takes over a reservation before its whole time has passed.
fn patience(idle: u64, reserved: bool) -> Duration {
    let behind = Duration::from_secs((idle / 60).min(60));
    match reserved {
        true => behind + Duration::from_secs(RESERVATION_SECONDS as u64),
        false => behind,
    }
}

impl Watch {
    pub fn new(home: &Path, session: &str, agent: &str, directory: &Path) -> Option<Self> {
        let fits = CLIENTS.contains(&agent) && !crate::harness::is_child();
        fits.then(|| Self {
            home: home.to_owned(),
            session: session.to_owned(),
            agent: agent.to_owned(),
            directory: directory.to_owned(),
            next: Instant::now() + LOOK,
            seen: HashMap::new(),
            given: None,
        })
    }

    /// The reminder to start a turn for now, if there is one.
    pub fn look(&mut self) -> Option<Wake> {
        if Instant::now() < self.next {
            return None;
        }
        self.next = Instant::now() + LOOK;
        let idle = idle(&self.home, &self.session);
        // The person hears of a turn that never ended, also when it counts no more.
        if idle.is_none() && !Woken::begun(&self.home) {
            return None;
        }
        let selected = crate::profile::resolve::selected(None, &self.directory).ok()??;
        follow(&selected, &self.session, &self.agent);
        // Kept apart from what the hooks keep of the same session.
        let name = format!("{} listener", self.session);
        let idle = idle.filter(|_| wakes(&selected, &name))?;
        let (session, agent) = (self.session.clone(), self.agent.clone());
        let found = within(&selected, &session, &agent, |mailbox| {
            self.reserve(mailbox, idle)
        });
        found.ok().flatten()
    }

    fn reserve(&mut self, mailbox: &Mailbox, idle: u64) -> Result<Option<Wake>, Error> {
        let waiting = mailbox.list(None, ListStatus::Unread, LIST_LIMIT, true, true)?;
        let fits = |one: &Receipt| {
            let item = &one.message;
            item.audience == Some(Audience::Agent) && item.may_wake()
        };
        let waiting: Vec<Receipt> = waiting.into_iter().filter(fits).collect();
        self.seen
            .retain(|id, _| waiting.iter().any(|one| one.message.id == *id));
        // Asked again in a moment only for one that is left to others so long.
        self.next = Instant::now() + LATER;
        for one in &waiting {
            let (item, now) = (&one.message, Instant::now());
            let seen = self
                .seen
                .entry(item.id.clone())
                .or_insert((one.version, now));
            if seen.0 != one.version {
                *seen = (one.version, now);
            }
            if seen.1.elapsed() < patience(idle, item.wake_until.is_some()) {
                self.next = Instant::now() + LOOK;
                continue;
            }
            if let Some(reserved) = take(&self.home, mailbox, item)? {
                self.given = Some(reserved.message);
                return Ok(Some(Wake {
                    id: item.id.clone(),
                    text: notice(item),
                }));
            }
        }
        Ok(None)
    }

    /// The client did not take the notice: another session may have it.
    pub fn declined(&mut self) {
        let Some(item) = self.given.take() else {
            return;
        };
        Woken::end(&self.home, &item.id);
        let selected = crate::profile::resolve::selected(None, &self.directory);
        if let Ok(Some(selected)) = selected {
            let update = Update {
                token: item.wake_token.as_deref(),
                ..blank(item.occurrence)
            };
            // One that is not given back is free after its time.
            let _ = within(&selected, &self.session, &self.agent, |mailbox| {
                mailbox.update(&item.scope, &item.id, Action::Retry, &update)
            });
        }
    }
}

fn within<T>(
    selected: &Resolved,
    session: &str,
    agent: &str,
    act: impl FnOnce(&Mailbox) -> Result<T, Error>,
) -> Result<T, Error> {
    let mut mounts = selected.mounts().map_err(Error::Value)?;
    mounts.retain(|mount| !mount.read_only);
    let store = selected.open_mounts()?;
    let actor = Actor::parse(&format!("{agent}:reminder")).map_err(Error::Value)?;
    let mailbox = Mailbox::of_mounts(store.as_ref(), &mounts, Some(session)).with_actor(actor);
    act(&mailbox)
}

/// Whether the turn that a reminder started on this machine has done its work.
/// When it has not in all its time, or in its last try, nobody may be there to
/// answer a question of its client: the person gets a reminder that says so.
fn follow(selected: &Resolved, session: &str, agent: &str) {
    let home = &selected.home;
    let Some(turn) = Woken::check(home) else {
        return;
    };
    let took = millis().saturating_sub(turn.at);
    let last = Woken::of(home).tries(&turn.id, millis()) >= DAILY;
    let over = within(selected, session, agent, |mailbox| {
        let item = mailbox.view(&turn.scope, &turn.id)?.message;
        let told = match state(&item, &turn, mailbox.now()) {
            State::Over => return Ok(true),
            State::Free => last,
            State::Held => took >= LONGEST,
            State::Left => took >= TURN,
        };
        if told {
            mailbox.send(&unfinished(&item), &to_person(&turn.scope, mailbox))?;
        }
        Ok(told || !item.wake_accepted)
    });
    // One that no session here can read any more does not hold the others up.
    if over.unwrap_or(took >= LONGEST) {
        Woken::end(home, &turn.id);
    }
}

enum State {
    Over,
    /// Given back: another session may take it.
    Free,
    Held,
    Left,
}

fn state(item: &InboxMessage, turn: &Turn, now: crate::store::time::Stamp) -> State {
    let read = !item.actionable && item.read_at.is_some();
    match item {
        _ if item.status != "open" || item.occurrence != turn.occurrence || read => State::Over,
        _ if item.claimed(now) => State::Held,
        _ if !item.wake_accepted => State::Free,
        _ => State::Left,
    }
}

/// Where the reminder is, and never what it says: the agent reads that through
/// the tool, which marks it as an agent's words.
fn notice(item: &InboxMessage) -> String {
    let template = block(MESSAGES, "woken").expect("messages.yaml carries the notice");
    let words = [
        ("id", item.id.as_str()),
        ("occurrence", &item.occurrence.to_string()),
        ("scope", item.scope.as_str()),
    ];
    render(&template, &words).trim_end().to_owned()
}

fn unfinished(item: &InboxMessage) -> String {
    render(&say("unfinished"), &[("body", &item.body)])
}

fn to_person<'a>(scope: &'a str, mailbox: &Mailbox) -> Send<'a> {
    Send {
        scope,
        conversation: None,
        turn: None,
        delivery: Delivery::NextActivity,
        actionable: true,
        due_at: Some(mailbox.now()),
        delay_seconds: None,
        about: None,
        about_turn: None,
        context: None,
        audience: Some(Audience::User),
        repeat: None,
    }
}

/// The reminder a notice names: its ID, occurrence and scope.
fn named(prompt: &str) -> Option<(String, i64, String)> {
    let line = prompt.lines().take(2);
    let line = { line }.find(|line| line.starts_with(REMINDER))?;
    let mut found = ["message ", "occurrence ", "scope "].iter().map(|word| {
        let from = line.find(word)? + word.len();
        let rest = &line[from..];
        Some(rest[..rest.find([',', ']'])?].to_owned())
    });
    let mut next = || found.next().flatten();
    Some((next()?, next()?.parse().ok()?, next()?))
}

/// A prompt that a reminder started: take it now, just before the agent begins.
/// What the agent reads instead when it is not this session's any more: the
/// machine may have slept since the notice was made, or the person has turned
/// waking off.
pub fn confirm(selected: &Resolved, payload: &Payload, agent: &str, session: &str) -> Option<Told> {
    let (id, occurrence, scope) = named(payload.get("prompt")?.as_str()?)?;
    let home = &selected.home;
    let standing = Standing::of(home, session);
    // Counted first: a turn that nothing counts is not begun.
    let counted = Switch::of(home).admits(&standing.mode) && Woken::confirm(home, &id);
    let taken = counted
        && within(selected, session, agent, |mailbox| {
            let item = mailbox.view(&scope, &id)?.message;
            let update = Update {
                token: item.wake_token.as_deref(),
                ..blank(occurrence)
            };
            mailbox.update(&scope, &id, Action::Accepted, &update)
        })
        .is_ok();
    if !taken {
        Woken::refuse(home, &id, counted);
    }
    glance::changed(home);
    (!taken).then(|| Told {
        text: say("not_yours"),
        screen: say("screen_not_yours"),
    })
}

#[cfg(test)]
mod tests;
