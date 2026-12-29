//! Vibe starts no turn when something happens outside it, but its agent can
//! schedule a prompt, and a hook can end that turn before the model is asked.
//! So the agent schedules one fixed prompt, and this answers it: the turn goes
//! on only when a message is there that may start one. The host decides that
//! as for any session that listens, for the moment the check takes.

use std::cell::RefCell;
use std::io;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::turn::{Kept, Told, moment, now};
use super::wait::{Notice, Wait};
use super::words::{passage, say};
use super::{machine, session};
use crate::clients::chat_notices;
use crate::record::payload::Payload;

pub const CLIENT: &str = "vibe";
/// Seconds between two checks, as the agent is asked to schedule them.
pub const EVERY: &str = "300";
/// Without a prompt of the person for this long, the schedule is given back: it
/// survives a resume, so an old session would go on looking for weeks.
const DAY: u64 = 86_400;
/// Vibe lets the turn go on when a hook takes a minute.
const PATIENCE: Duration = Duration::from_secs(10);

/// What one session has scheduled.
#[derive(Clone, Default, Deserialize, Serialize)]
pub(super) struct Checks {
    /// Once it was, it is not asked for again: a person may have removed it.
    pub(super) set: bool,
    /// When the person last wrote something here.
    person: u64,
    /// When the agent was last asked to end the schedule.
    ended: u64,
}

impl Checks {
    /// The person is here.
    pub(super) fn seen(&mut self, now: u64) {
        self.person = now;
    }

    /// Whether this check ends the schedule, and whether the agent has to hear
    /// it: once a day, should it not do it.
    fn over(&mut self, on: bool, now: u64) -> Option<bool> {
        if self.person == 0 {
            // A branch of a session keeps the schedule and not what is known here.
            self.person = now;
        }
        if on && now < self.person.saturating_add(DAY) {
            self.set = true;
            return None;
        }
        self.set = false;
        let tell = now >= self.ended.saturating_add(DAY);
        if tell {
            self.ended = now;
        }
        Some(tell)
    }
}

/// What a check comes to.
pub enum Check {
    /// The turn ends before the model is asked. Only the prompt as neosian wrote
    /// it is hidden: a person may have written below a title they copied.
    Nothing { hidden: bool },
    /// It goes on, and the agent is told this.
    Told(Told),
}

/// The prompt an agent schedules, word for word.
pub fn prompt() -> String {
    format!("{}\n{}", say("check_title"), say("check_prompt"))
}

/// Whether a prompt is a check. Its first line names it and the rest is there;
/// an agent that worded the rest differently still scheduled it.
fn ours(text: &str) -> bool {
    let mut lines = text.trim().splitn(2, '\n');
    lines.next().map(str::trim) == Some(&say("check_title")) && lines.next().is_some()
}

/// Whether it is neosian's prompt word for word, however its lines were broken.
fn exact(text: &str) -> bool {
    text.split_whitespace().eq(prompt().split_whitespace())
}

fn word<'a>(payload: &'a Payload, key: &str) -> &'a str {
    payload.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Whether this hook call is a check and not something the person wrote.
pub(super) fn is_check(payload: &Payload, agent: &str) -> bool {
    agent == CLIENT && moment(payload, agent) == Some(true) && ours(word(payload, "prompt"))
}

/// Whether the agent has just scheduled the check.
pub(super) fn scheduled(payload: &Payload, agent: &str) -> bool {
    let name = word(payload, "tool_name");
    agent == CLIENT
        && matches!(name, "cron" | "vibe.cron")
        && word(payload, "tool_status") != "failure"
        && ours(payload["tool_input"]["prompt"].as_str().unwrap_or(""))
}

/// The answer to a check, or None for anything else a hook is called with.
pub fn check(payload: &Payload, agent: &str, session: &str) -> Option<Check> {
    if !is_check(payload, agent) || crate::harness::is_child() {
        return None;
    }
    let home = crate::profile::files::home().ok()?;
    let mut kept = Kept::of(&home, session);
    let on = machine::opened(&home) && !chat_notices::quiet(agent);
    let over = kept.checks.over(on, now());
    // Without a note of it, it would be told again and again.
    let kept = kept.save(&home, session);
    let told = match over {
        Some(tell) => (tell && kept).then(|| Told {
            text: passage("check_over", &[]),
            screen: say("check_over_screen"),
        }),
        None => listen(&home, payload, agent, session).map(|text| Told {
            text,
            screen: say("check_told"),
        }),
    };
    let hidden = exact(word(payload, "prompt"));
    Some(told.map_or(Check::Nothing { hidden }, Check::Told))
}

/// The notice of a message that may start a turn here now. A host that does
/// not answer has none; the next check asks again.
fn listen(home: &Path, payload: &Payload, agent: &str, session: &str) -> Option<String> {
    let directory = payload.get("cwd").and_then(Value::as_str);
    let found = RefCell::new(None);
    let hand = |notice: &Notice| {
        found.replace(Some(notice.text.clone()));
        true
    };
    let wait = Wait {
        home,
        session,
        agent,
        project: directory.and_then(|at| session::project(Path::new(at))),
        text: false,
        once: true,
        notices: true,
        used: None,
        known: None,
        closed: false,
        brief: true,
        timeout: Some(PATIENCE),
        hand: Some(&hand),
    };
    let _ = wait.run(&mut io::sink());
    found.into_inner()
}

/// Whether this session has the check already, for what its agent is told
/// after it wrote to someone.
pub(super) fn has(home: &Path, session: &str) -> bool {
    Kept::of(home, session).checks.set
}

#[cfg(test)]
mod tests {
    use super::{Checks, DAY, exact, ours, prompt, scheduled};
    use crate::record::payload::parse_payload;
    use serde_json::json;

    #[test]
    fn a_check_is_known_by_its_first_line_and_a_prompt_of_the_person_is_none() {
        assert!(ours(&prompt()) && ours(&format!("  {}\n", prompt())));
        let title = prompt().lines().next().unwrap().to_owned();
        assert!(ours(&format!("{title}\nLook for messages.")));
        assert!(exact(&prompt().replace(' ', "\n")));
        assert!(!exact(&format!("{}\nWhat is this?", prompt())));
        for text in ["", "look for messages", &title, "Look\nfor messages"] {
            assert!(!ours(text), "{text}");
        }
        assert!(!ours(&format!("What does this do?\n{}", prompt())));
    }

    #[test]
    fn a_schedule_ends_a_day_after_the_person_wrote_last() {
        let mut checks = Checks::default();
        assert_eq!(checks.over(true, 1_000), None);
        assert!(checks.set);
        assert_eq!(checks.over(true, 999 + DAY), None);
        assert_eq!(checks.over(true, 1_000 + DAY), Some(true));
        assert!(!checks.set);
        // It is still there: the agent is not asked at every check.
        assert_eq!(checks.over(true, 1_300 + DAY), Some(false));
        checks.seen(1_400 + DAY);
        assert_eq!(checks.over(true, 1_600 + DAY), None);
        assert_eq!(checks.over(false, 1_900 + DAY), Some(false));
        assert_eq!(checks.over(false, 1_000 + 2 * DAY), Some(true));
    }

    #[test]
    fn a_session_is_known_to_have_scheduled_it() {
        let call = |name: &str, status: &str, text: &str| {
            let call = json!({"hook_event_name": "post_tool", "session_id": "s",
                "tool_name": name, "tool_status": status, "tool_call_id": "c",
                "tool_input": {"action": "schedule", "interval_seconds": 300, "prompt": text}});
            scheduled(&parse_payload(&call.to_string(), "vibe").unwrap(), "vibe")
        };
        assert!(call("vibe.cron", "success", &prompt()));
        assert!(!call("vibe.cron", "failure", &prompt()));
        assert!(!call("vibe.cron", "success", "Run the tests"));
        assert!(!call("bash", "success", &prompt()));
    }
}
