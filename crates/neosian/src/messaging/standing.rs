//! What is known of a session's current turn: who started it, whether it read
//! what a contact wrote, and how its client asks for permission. The limits on
//! what a reminder may start rest on this and not on what an agent remembers.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::messaging::waking::LONGEST;
use crate::record::payload::{PROMPT_EVENT, Payload, STOP_EVENT};

/// The first words of the notice that starts a turn for a reminder.
pub const REMINDER: &str = "[neosian reminder";
/// The same where the extension of Pi or OpenCode gives the message itself.
const DELIVERY: &str = "[neosian delivery";
const CHAT: &str = "[neosian chat]";
const TASK: &str = "<task-notification>";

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
    /// When the last turn began or ended, and when the person last wrote, in
    /// milliseconds.
    pub used: u64,
    pub person: u64,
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
    pub fn of(home: &Path, session: &str) -> Self {
        let text = std::fs::read_to_string(file(home, session)).unwrap_or_default();
        let mut now: Self = serde_json::from_str(&text).unwrap_or_default();
        // It could have been this one.
        let read = std::fs::read_to_string(unnamed(home)).unwrap_or_default();
        now.contact |= read.parse().is_ok_and(|read: u64| read > now.person);
        now
    }

    fn save(&self, home: &Path, session: &str) {
        let text = serde_json::to_string(self).expect("plain data");
        crate::chat::closed::keep(&file(home, session), &text);
    }

    /// Take note of a hook's call: whether a turn of the session begins with it.
    pub fn note(home: &Path, session: &str, payload: &Payload) -> bool {
        let text = |key: &str| payload.get(key).and_then(Value::as_str).unwrap_or("");
        if !text("agent_id").is_empty() {
            return false; // A subagent's.
        }
        match text("hook_event_name") {
            PROMPT_EVENT => {
                Self::prompted(home, session, text("prompt"), text("permission_mode"));
                return true;
            }
            "MailboxReceived" => {
                Self::prompted(home, session, text("text"), "");
            }
            STOP_EVENT => {
                let mut now = Self::of(home, session);
                if now.busy {
                    (now.busy, now.used) = (false, millis());
                    now.save(home, session);
                }
            }
            _ => {}
        }
        false
    }

    fn prompted(home: &Path, session: &str, prompt: &str, mode: &str) -> Self {
        let before = Self::of(home, session);
        let (chat, task) = (begins(prompt, CHAT), begins(prompt, TASK));
        let reminder = begins(prompt, REMINDER) || begins(prompt, DELIVERY);
        let (away, used) = (chat || task || reminder, millis());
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
        now
    }

    /// The session read a chat with a contact.
    pub fn heard(home: &Path, session: Option<&str>) {
        let Some(session) = session else {
            crate::chat::closed::keep(&unnamed(home), &millis().to_string());
            return;
        };
        let mut now = Self::of(home, session);
        if !now.contact {
            now.contact = true;
            now.save(home, session);
        }
    }

    /// Whether a turn runs on this machine now that is `such`.
    fn runs(home: &Path, such: impl Fn(&Self) -> bool) -> bool {
        let since = millis().saturating_sub(LONGEST);
        let kept = std::fs::read_dir(home.join("reminders/turns")).ok();
        let texts = kept.into_iter().flatten().flatten();
        let mut turns = texts.filter_map(|one| {
            let text = std::fs::read_to_string(one.path()).ok()?;
            serde_json::from_str::<Self>(&text).ok()
        });
        turns.any(|turn| turn.busy && turn.used > since && such(&turn))
    }

    /// Whether the person began the turn that `session` is in. One that nothing
    /// is known of has a client that tells nothing, or is a wrong name: then no
    /// turn may run here that something else began.
    pub fn typed(home: &Path, session: &str) -> bool {
        let named = Self::of(home, session);
        let known = match named.used {
            0 => !Self::runs(home, |turn| turn.away),
            _ => named.busy && !named.away,
        };
        known && !crate::harness::is_child()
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
mod tests {
    use super::Standing;
    use crate::testing::Scratch;
    use serde_json::json;

    fn prompt(home: &std::path::Path, text: &str) -> Standing {
        let event = json!({"hook_event_name": "UserPromptSubmit", "prompt": text,
            "permission_mode": "default"});
        assert!(Standing::note(home, "s", event.as_object().unwrap()));
        Standing::of(home, "s")
    }

    #[test]
    fn a_turn_is_known_by_what_started_it() {
        let scratch = Scratch::new("standing");
        let home = scratch.path();
        let chat = "[neosian chat] An agent of \"Ada\" wrote to you.";
        let task = "<task-notification>\n<status>completed</status>";
        assert_eq!(Standing::refusal(home, "s"), Some("wake_unknown"));
        let person = prompt(home, "Please go on");
        assert!(!person.away && person.mode == "default");
        assert_eq!(Standing::refusal(home, "s"), None);
        // What a contact wrote stays with the session until the person writes.
        assert!(prompt(home, chat).away);
        Standing::heard(home, Some("s"));
        prompt(home, task);
        assert_eq!(Standing::refusal(home, "s"), Some("wake_contact"));
        prompt(home, "Thank you");
        assert_eq!(Standing::refusal(home, "s"), None);
        // A background task of a woken turn goes on with it, also after a chat.
        // One that a chat started may be answered, but it wakes nothing either.
        let woken = "The neosian-chat plugin sent a message:\n[neosian reminder — message 1]";
        prompt(home, woken);
        assert_eq!(Standing::refusal(home, "s"), Some("wake_chain"));
        assert!(prompt(home, task).reminder);
        assert!(!prompt(home, chat).reminder);
        assert_eq!(Standing::refusal(home, "s"), Some("wake_chain"));
        assert!(prompt(home, task).reminder);
        assert!(!prompt(home, "Thank you").reminder && !prompt(home, task).reminder);
        // A turn is over with its Stop, and a subagent's calls are not the session's.
        for (more, busy) in [("a-1", true), ("", false)] {
            let stop = json!({"hook_event_name": "Stop", "agent_id": more});
            assert!(!Standing::note(home, "s", stop.as_object().unwrap()));
            assert_eq!(Standing::of(home, "s").busy, busy);
        }
        // Another session's name helps only while a turn runs in it, and no turn
        // that is held back does beside it.
        let refusal = || Standing::refusal(home, "s");
        assert_eq!(refusal(), Some("wake_unknown"));
        prompt(home, "Go on");
        assert_eq!(refusal(), None);
        Standing::heard(home, Some("t"));
        assert_eq!(refusal(), None);
        let mut other = Standing::of(home, "t");
        (other.busy, other.used) = (true, super::millis());
        other.save(home, "t");
        assert_eq!(refusal(), Some("wake_elsewhere"));
        // A woken turn beside it may have it save nothing that wakes, but what the
        // session finds out itself comes from no contact.
        (other.contact, other.chain) = (false, true);
        other.save(home, "t");
        assert_eq!(refusal(), Some("wake_elsewhere"));
        assert_eq!(Standing::doubt(home, "s"), None);
        other.busy = false;
        other.save(home, "t");
        // One that did not say its name could have been any session here.
        assert_eq!(refusal(), None);
        std::fs::write(super::unnamed(home), (super::millis() + 1).to_string()).unwrap();
        assert_eq!(Standing::refusal(home, "s"), Some("wake_contact"));
    }
}
