use super::{AGAIN, Began, Standing, millis};
use crate::messaging::waking::LONGEST;
use crate::testing::Scratch;
use serde_json::json;
use std::path::Path;

fn prompt(home: &Path, text: &str) -> Standing {
    begin(home, "s", text)
}

fn begin(home: &Path, session: &str, text: &str) -> Standing {
    let event = json!({"hook_event_name": "UserPromptSubmit", "prompt": text,
        "permission_mode": "default"});
    let event = event.as_object().unwrap();
    assert!(Standing::note(home, session, "claude-code", event));
    Standing::of(home, session)
}

fn hook(home: &Path, session: &str, event: &str) {
    let event = json!({"hook_event_name": event});
    assert!(!Standing::note(
        home,
        session,
        "claude-code",
        event.as_object().unwrap()
    ));
}

/// The last that was heard of its turn is `by` milliseconds older.
fn age(home: &Path, session: &str, by: u64) {
    let mut kept = Standing::kept(home, session);
    kept.used -= by;
    kept.save(home, session);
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
        let stop = stop.as_object().unwrap();
        assert!(!Standing::note(home, "s", "claude-code", stop));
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
    (other.busy, other.used) = (true, millis());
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
    std::fs::write(super::unnamed(home), (millis() + 1).to_string()).unwrap();
    assert_eq!(Standing::refusal(home, "s"), Some("wake_contact"));
}

#[test]
fn a_turn_nobody_ended_is_over_after_its_longest_time() {
    let scratch = Scratch::new("standing-lost");
    let home = scratch.path();
    prompt(home, "Go on");
    age(home, "s", LONGEST - AGAIN);
    assert!(Standing::of(home, "s").busy);
    // One that works on is not lost, however long ago it began.
    hook(home, "s", "PostToolUse");
    age(home, "s", LONGEST - AGAIN);
    assert!(Standing::of(home, "s").busy);
    age(home, "s", 2 * AGAIN);
    assert!(!Standing::of(home, "s").busy);
    assert_eq!(Standing::began(home, "s"), Began::Else);
    assert_eq!(Standing::unshown(home, "s"), Some("show_idle"));
    assert_eq!(Standing::doubt(home, "s"), Some("wake_unknown"));
    // It may still run all the same, so nothing else is started in it.
    assert!(!Standing::ended(home, "s"));
    Standing::heard(home, Some("s"));
    assert!(!Standing::ended(home, "s"));
    hook(home, "s", "PostToolUse");
    assert!(Standing::of(home, "s").busy);
    age(home, "s", LONGEST);
    hook(home, "s", "Stop");
    let over = Standing::of(home, "s");
    assert!(Standing::ended(home, "s") && over.used + AGAIN > millis());
    // It goes on where a hook of the person's takes the end back.
    hook(home, "s", "PostToolUse");
    assert!(Standing::of(home, "s").busy);
    // Nothing is made up of a session whose prompt nobody saw.
    hook(home, "t", "PostToolUse");
    assert_eq!(Standing::of(home, "t").used, 0);
}

#[test]
fn the_name_of_the_persons_session_helps_no_other_turn() {
    let scratch = Scratch::new("standing-names");
    let home = scratch.path();
    let began = |session: &str| Standing::began(home, session);
    assert_eq!(began("nobody"), Began::Person);
    prompt(home, "Send it");
    assert_eq!(
        (began("s"), Standing::unshown(home, "s")),
        (Began::Person, None)
    );
    // A turn that an own agent's message began.
    let chat = "[neosian chat] An agent wrote to you.";
    begin(home, "t", chat);
    assert_eq!((began("s"), began("t")), (Began::Unsure, Began::Else));
    assert_eq!(began("nobody"), Began::Else);
    assert!(!Standing::woken(home) && Standing::unshown(home, "s").is_none());
    // What it reads of a contact comes on no other session's page.
    Standing::heard(home, Some("t"));
    assert_eq!(Standing::unshown(home, "s"), Some("show_elsewhere"));
    assert_eq!(Standing::unshown(home, "t"), None);
    // Nor does it when it reads without a name, whatever happens meanwhile.
    begin(home, "t", "Look what they wrote");
    assert_eq!(Standing::unshown(home, "s"), None);
    std::fs::write(super::unnamed(home), (millis() + 1).to_string()).unwrap();
    for event in ["PostToolUse", "Stop", "PostToolUse"] {
        hook(home, "s", event);
    }
    assert!(Standing::of(home, "s").contact);
    assert_eq!(Standing::unshown(home, "s"), Some("show_elsewhere"));
    std::fs::remove_file(super::unnamed(home)).unwrap();
    assert!(!Standing::of(home, "s").contact);
    hook(home, "t", "Stop");
    assert_eq!(
        (began("s"), Standing::unshown(home, "s")),
        (Began::Person, None)
    );
    begin(home, "t", "[neosian reminder \u{2014} message 1]");
    assert!(Standing::woken(home) && began("s") == Began::Unsure);
    // A session that crashed holds nobody up for ever.
    age(home, "t", LONGEST);
    assert!(!Standing::woken(home) && began("s") == Began::Person);
}

#[test]
fn a_check_that_vibe_scheduled_is_no_prompt_of_the_person() {
    let scratch = Scratch::new("standing-check");
    let home = scratch.path();
    let begin = |agent: &str, text: &str| {
        let event = json!({"hook_event_name": "pre_agent", "session_id": "s", "prompt": text});
        let event = crate::record::payload::parse_payload(&event.to_string(), agent);
        assert_eq!(
            Standing::note(home, "s", agent, &event.unwrap()),
            agent == "vibe"
        );
        Standing::of(home, "s")
    };
    let person = begin("vibe", "Go on").person;
    assert!(person > 0 && Standing::began(home, "s") == Began::Person);
    Standing::heard(home, Some("s"));
    let check = begin("vibe", &crate::chat::checking::prompt());
    assert!(check.away && check.busy && check.contact && !check.reminder);
    assert_eq!(check.person, person);
    assert_eq!(Standing::began(home, "s"), Began::Else);
    assert_eq!(Standing::refusal(home, "s"), Some("wake_contact"));
    // The person's own words end that, also when they write of the check.
    let asked = begin("vibe", "What does neosian: look for messages do?");
    assert!(!asked.away && !asked.contact);
    assert_eq!(Standing::began(home, "s"), Began::Person);
}
