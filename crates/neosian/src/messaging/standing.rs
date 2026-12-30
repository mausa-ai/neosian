//! What is known of a session's current turn: who started it, whether it read
//! what a contact wrote, and how its client asks for permission. The limits on
//! what a reminder may start rest on this and not on what an agent remembers.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::chat::checking::is_check;
use crate::messaging::waking::LONGEST;
use crate::record::payload::{PROMPT_EVENT, Payload, STOP_EVENT, TOOL_EVENT};

/// The first words of the notice that starts a turn for a reminder.
pub const REMINDER: &str = "[neosian reminder";
/// The same where the extension of Pi or OpenCode gives the message itself.
const DELIVERY: &str = "[neosian delivery";
const CHAT: &str = "[neosian chat]";
const TASK: &str = "<task-notification>";
/// Milliseconds after which a turn that still works is noted anew.
const AGAIN: u64 = 600_000;

/// Kept for one session, by the name its context banner gives it.
#[derive(Clone, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Standing {
    /// A turn runs.
    pub busy: bool,
    /// Something else than the person started this turn: they may not be there.
    pub away: bool,
    /// A reminder started it, or started the background task that did.
    pub reminder: bool,
    /// The same, or one did so before it since the person last wrote.
    pub chain: bool,
    /// The session read what a contact wrote since the person last did.
    pub contact: bool,
    /// The client's permission mode at the last prompt.
    pub mode: String,
    /// When the last turn began, was last seen at work or ended, and when the
    /// person last wrote, in milliseconds.
    pub used: u64,
    pub person: u64,
}

/// Who began the turn that a session names.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Began {
    Person,
    /// Something else, or nothing is known of it.
    Else,
    /// The person began the named one. Another runs beside it that something else
    /// began, and an agent can name a session that is not its own.
    Unsure,
}

pub fn millis() -> u64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis() as u64)
}

fn file(home: &Path, session: &str) -> PathBuf {
    let name = crate::clients::receipt::sha256(session.as_bytes());
    home.join("reminders/turns").join(format!("{name}.json"))
}

/// Holds when a session that did not say its name read a contact's chat.
fn unnamed(home: &Path) -> PathBuf {
    home.join("reminders/turns/unnamed")
}

/// Whether one of the first lines of the prompt starts with `mark`: a client may
/// put a line of its own before it.
fn begins(prompt: &str, mark: &str) -> bool {
    prompt.lines().take(2).any(|line| line.starts_with(mark))
}

impl Standing {
    /// What is known of `session` now.
    pub fn of(home: &Path, session: &str) -> Self {
        let mut now = Self::kept(home, session);
        now.busy = now.runs_yet();
        // It could have been this one.
        let read = std::fs::read_to_string(unnamed(home)).unwrap_or_default();
        now.contact |= read.parse().is_ok_and(|read: u64| read > now.person);
        now
    }

    /// Whether its turn can still run. A session that crashed, or whose person
    /// stopped it, never says that the turn is over.
    fn runs_yet(&self) -> bool {
        self.busy && self.used > millis().saturating_sub(LONGEST)
    }

    /// Whether the last turn of `session` was seen to end. One that was not may
    /// still run, however long ago it began.
    pub fn ended(home: &Path, session: &str) -> bool {
        !Self::kept(home, session).busy
    }

    /// The same as it was written down.
    fn kept(home: &Path, session: &str) -> Self {
        let text = std::fs::read_to_string(file(home, session)).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    fn save(&self, home: &Path, session: &str) {
        let text = serde_json::to_string(self).expect("plain data");
        crate::chat::closed::keep(&file(home, session), &text);
    }

    /// Take note of a hook's call: whether a turn of the session begins with it.
    pub fn note(home: &Path, session: &str, agent: &str, payload: &Payload) -> bool {
        let text = |key: &str| payload.get(key).and_then(Value::as_str).unwrap_or("");
        if !text("agent_id").is_empty() {
            return false; // A subagent's.
        }
        match text("hook_event_name") {
            PROMPT_EVENT => {
                // Vibe's schedule wrote it, and no person.
                let check = is_check(payload, agent);
                let mode = text("permission_mode");
                Self::prompted(home, session, text("prompt"), mode, check);
                return true;
            }
            "MailboxReceived" => {
                Self::prompted(home, session, text("text"), "", false);
            }
            STOP_EVENT => {
                let mut now = Self::kept(home, session);
                if now.busy {
                    (now.busy, now.used) = (false, millis());
                    now.save(home, session);
                }
            }
            // It works on, also after an end that another hook took back.
            TOOL_EVENT => {
                let mut now = Self::kept(home, session);
                let since = millis().saturating_sub(now.used);
                if now.used > 0 && (!now.busy || since >= AGAIN) {
                    (now.busy, now.used) = (true, millis());
                    now.save(home, session);
                }
            }
            _ => {}
        }
        false
    }

    fn prompted(home: &Path, session: &str, prompt: &str, mode: &str, check: bool) {
        let before = Self::kept(home, session);
        let (chat, task) = (begins(prompt, CHAT), begins(prompt, TASK));
        let reminder = begins(prompt, REMINDER) || begins(prompt, DELIVERY);
        let (away, used) = (chat || task || reminder || check, millis());
        let now = Self {
            busy: true,
            away,
            // What a woken turn left running is still its work.
            reminder: reminder || (task && before.chain),
            chain: reminder || (away && before.chain),
            contact: before.contact && away,
            mode: mode.to_owned(),
            used,
            person: if away { before.person } else { used },
        };
        now.save(home, session);
    }

    /// The session read a chat with a contact.
    pub fn heard(home: &Path, session: Option<&str>) {
        let Some(session) = session else {
            crate::chat::closed::keep(&unnamed(home), &millis().to_string());
            return;
        };
        let mut now = Self::kept(home, session);
        if !now.contact {
            now.contact = true;
            now.save(home, session);
        }
    }

    /// Whether a turn runs on this machine now that is `such`.
    fn runs(home: &Path, such: impl Fn(&Self) -> bool) -> bool {
        Self::beside(home, "", such)
    }

    /// The same of every session but this one.
    fn beside(home: &Path, session: &str, such: impl Fn(&Self) -> bool) -> bool {
        let own = file(home, session);
        let kept = std::fs::read_dir(home.join("reminders/turns")).ok();
        let paths = kept.into_iter().flatten().flatten().map(|one| one.path());
        let mut turns = paths.filter(|path| *path != own).filter_map(|path| {
            let text = std::fs::read_to_string(path).ok()?;
            serde_json::from_str::<Self>(&text).ok()
        });
        turns.any(|turn| turn.runs_yet() && such(&turn))
    }

    /// Who began the turn that `session` is in. One that nothing is known of has
    /// a client that tells nothing, or is a wrong name. For the person's own no
    /// turn may run here that something else began: it could be the one that asks.
    pub fn began(home: &Path, session: &str) -> Began {
        let named = Self::of(home, session);
        let theirs = named.used == 0 || (named.busy && !named.away);
        match theirs && !crate::harness::is_child() {
            true if !Self::runs(home, |turn| turn.away) => Began::Person,
            true if named.used > 0 => Began::Unsure,
            _ => Began::Else,
        }
    }

    /// Whether a turn runs on this machine that a reminder started. Whoever asks
    /// can be the one in it, also when it names another session.
    pub fn woken(home: &Path) -> bool {
        Self::runs(home, |turn| turn.reminder)
    }

    /// Why nothing goes on the page of `session` now, as the name of a sentence:
    /// no turn runs in it, or one runs beside it that read a contact's words and
    /// could have named it.
    pub fn unshown(home: &Path, session: &str) -> Option<&'static str> {
        let named = Self::of(home, session);
        if named.used > 0 && !named.busy {
            return Some("show_idle");
        }
        // Who read them without a name could be any of those that run.
        let such = |turn: &Self| turn.contact || named.contact;
        let own = Self::kept(home, session).contact;
        (!own && Self::beside(home, session, such)).then_some("show_elsewhere")
    }

    /// Why what `session` writes into a reminder may come from a contact, as the
    /// name of a sentence. An agent can name another session than its own, by
    /// mistake or because it was talked into it: the named one must be in a turn,
    /// and no other turn may have read a contact's words.
    pub fn doubt(home: &Path, session: &str) -> Option<&'static str> {
        let named = Self::of(home, session);
        match named.busy && !crate::harness::is_child() {
            _ if named.contact && named.used > 0 => Some("wake_contact"),
            false => Some("wake_unknown"),
            true => Self::runs(home, |turn| turn.contact).then_some("wake_elsewhere"),
        }
    }

    /// Why a reminder that it saves now may not start a turn: that too, and one
    /// that a reminder started could go on for ever.
    pub fn refusal(home: &Path, session: &str) -> Option<&'static str> {
        let chain = Self::of(home, session).chain;
        Self::doubt(home, session)
            .or_else(|| chain.then_some("wake_chain"))
            .or_else(|| Self::runs(home, |turn| turn.chain).then_some("wake_elsewhere"))
    }
}

#[cfg(test)]
mod tests;
