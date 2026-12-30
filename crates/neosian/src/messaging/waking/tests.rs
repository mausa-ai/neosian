use super::ledger::{DAILY, Woken};
use super::{LONGEST, Switch, account, named, patience, refused, running};
use crate::messaging::standing::millis;
use crate::messaging::types::{InboxMessage, decode};
use crate::testing::Scratch;

const MINUTE: u64 = 60_000;

fn item(id: &str) -> InboxMessage {
    let at = "2026-12-27T10:00:00Z";
    let kept = serde_json::json!({
        "format": 1, "id": "26f2c9a4-5a0e-4a35-9a3e-0f3f7a9a6c11", "scope": "user:unit",
        "actor": "claude-code:one", "body": "Look again", "created_at": at, "due_at": at, "delivery": "wake",
        "actionable": true, "occurrence": 1, "status": "open", "for": "agent",
    });
    InboxMessage {
        id: id.to_owned(),
        ..decode(&kept.to_string()).unwrap()
    }
}

#[test]
fn the_switch_is_off_until_the_person_turns_it_on() {
    let scratch = Scratch::new("wake-switch");
    let home = scratch.path();
    assert!(!Switch::of(home).admits("default"));
    Switch::On.set(home).unwrap();
    let on = Switch::of(home);
    assert!(on.admits("default") && on.admits("acceptEdits") && on.admits("plan"));
    for mode in ["bypassPermissions", "dontAsk", "auto", ""] {
        assert!(!on.admits(mode), "{mode}");
    }
    Switch::Unasked.set(home).unwrap();
    assert!(Switch::of(home).admits("bypassPermissions") && Switch::of(home).admits(""));
    // Off for the account wins, and this machine's own choice is kept.
    account(home, false);
    assert!(refused(home) && Switch::of(home) == Switch::Off);
    account(home, true);
    assert!(Switch::of(home) == Switch::Unasked);
    Switch::Off.set(home).unwrap();
    Switch::Off.set(home).unwrap();
    assert!(Switch::of(home) == Switch::Off);
}

#[test]
fn one_turn_at_a_time_and_a_reserved_one_counts_for_a_minute() {
    let scratch = Scratch::new("woken");
    let home = scratch.path();
    assert!(Woken::begin(home, &item("a")) && running(home));
    assert!(!Woken::begin(home, &item("b")));
    // Its client never took it: nothing was used up.
    Woken::backdate(home, MINUTE);
    assert!(!running(home) && Woken::begin(home, &item("b")));
    assert!(!Woken::confirm(home, "a") && Woken::confirm(home, "b"));
    // The same notice again neither counts nor ends the turn that runs.
    assert!(!Woken::confirm(home, "b"));
    Woken::refuse(home, "b", false);
    Woken::end(home, "a");
    let (kept, now) = (Woken::of(home), millis());
    assert_eq!((kept.tries("a", now), kept.tries("b", now)), (0, 1));
    // One that began holds the others up until it is over, and is looked at
    // once a minute.
    assert!(running(home) && Woken::check(home).is_none());
    Woken::backdate(home, 40 * MINUTE);
    assert!(running(home) && Woken::check(home).is_some_and(|turn| turn.id == "b"));
    assert!(Woken::check(home).is_none());
    Woken::end(home, "b");
    assert!(!running(home) && !Woken::begun(home));
    // One that was counted and then not begun counts no more.
    assert!(Woken::begin(home, &item("c")) && Woken::confirm(home, "c"));
    Woken::refuse(home, "c", true);
    assert!(!running(home) && Woken::of(home).tries("c", now) == 0);
}

#[test]
fn three_a_day_for_one_reminder_and_ten_an_hour_for_all() {
    let scratch = Scratch::new("woken-limits");
    let home = scratch.path();
    let turn = |id: &str| {
        let begun = Woken::begin(home, &item(id));
        Woken::confirm(home, id);
        Woken::end(home, id);
        begun
    };
    assert!((0..DAILY).all(|_| turn("a")) && !turn("a"));
    assert!((3..10).all(|one| turn(&one.to_string())) && !turn("b"));
    Woken::backdate(home, 61 * MINUTE);
    assert!(turn("b") && !turn("a"));
    Woken::backdate(home, 24 * 60 * MINUTE);
    assert!(turn("a"));
}

#[test]
fn the_session_used_last_goes_first_and_a_reservation_has_its_time() {
    let wait = |idle, reserved| patience(idle, reserved).as_secs();
    assert_eq!((wait(30, false), wait(600, false)), (0, 10));
    assert_eq!((wait(90_000, false), wait(30, true)), (60, 60));
}

#[test]
fn a_notice_names_its_reminder() {
    let line = "[neosian reminder — message 26f2, occurrence 3, scope workspace:c19]";
    let found = Some(("26f2".to_owned(), 3, "workspace:c19".to_owned()));
    assert_eq!(named(&format!("{line}\nA reminder")), found);
    assert_eq!(named(&format!("A plugin sent a message:\n{line}\n")), found);
    assert_eq!(named("Tell me about [neosian reminder]"), None);
    assert_eq!(named("[neosian reminder — message 26f2]"), None);
}

#[test]
fn a_turn_that_nobody_ended_does_not_stop_the_others_for_ever() {
    let scratch = Scratch::new("woken-lost");
    let home = scratch.path();
    assert!(Woken::begin(home, &item("a")) && Woken::confirm(home, "a"));
    // A listener looks once a minute, so one has seen it at its longest time.
    Woken::backdate(home, LONGEST + 2 * MINUTE);
    assert!(running(home) && !Woken::of(home).admits(millis()));
    Woken::backdate(home, 4 * MINUTE);
    assert!(!running(home) && Woken::of(home).admits(millis()));
    // Whoever looks first can still tell the person of it.
    assert!(Woken::begun(home) && Woken::check(home).is_some_and(|turn| turn.id == "a"));
    assert!(Woken::begin(home, &item("b")) && !Woken::begun(home));
}
