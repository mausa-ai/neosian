use super::*;
use crate::messaging::transitions::{Move, transition};
use crate::messaging::types::{Action, decode, encode};

const PARIS: Option<&str> = Some("Europe/Paris");

fn at(text: &str) -> Stamp {
    Stamp::parse(text).unwrap()
}

/// The dates of a rule after its first, each from the one before it.
fn dates(every: &str, first: &str, until: Option<&str>, count: usize) -> Vec<String> {
    let mut repeat = Repeat::new(every, at(first), until, PARIS).unwrap();
    let mut found = vec![];
    while let Some((next, due)) = repeat.completed(at(&repeat.date)) {
        assert_eq!(next.date, due.z());
        found.push(due.z());
        repeat = next;
        if found.len() == count {
            break;
        }
    }
    found
}

/// A reminder of `every` first due at `first`, saved a day before.
fn reminder(every: &str, first: &str, until: Option<&str>) -> InboxMessage {
    let text = include_str!("reminder.json").replace("{{due}}", &at(first).utc().z());
    let mut item = decode(&text).unwrap();
    item.repeat = Some(Repeat::new(every, at(first), until, PARIS).unwrap());
    item
}

fn act(item: &InboxMessage, action: Action, now: &str, due: Option<&str>) -> InboxMessage {
    tried(item, action, now, due).unwrap()
}

fn tried(
    item: &InboxMessage,
    action: Action,
    now: &str,
    due: Option<&str>,
) -> Result<InboxMessage, String> {
    let moved = Move {
        session: "worker",
        occurrence: item.occurrence,
        token: item.claim_token.as_deref(),
        now: at(now),
        outcome: Some("looked"),
        due_at: due.map(at),
    };
    transition(item, action, &moved)
}

#[test]
fn nine_in_the_morning_stays_nine_when_the_clocks_change() {
    // Paris leaves winter time on 2027-03-28 and summer time on 2027-10-31.
    assert_eq!(
        dates("daily", "2027-03-27T09:00:00+01:00", None, 2),
        ["2027-03-28T07:00:00Z", "2027-03-29T07:00:00Z"]
    );
    assert_eq!(
        dates("weekly", "2027-10-25T09:00:00+02:00", None, 1),
        ["2027-11-01T08:00:00Z"]
    );
    // Half past two does not exist on that night, so it is half past three.
    assert_eq!(
        dates("daily", "2027-03-27T02:30:00+01:00", None, 2),
        ["2027-03-28T01:30:00Z", "2027-03-29T00:30:00Z"]
    );
}

#[test]
fn the_31st_is_the_last_day_of_a_short_month_and_the_31st_again() {
    assert_eq!(
        dates("monthly", "2027-01-31T12:00:00Z", None, 3),
        [
            "2027-02-28T12:00:00Z",
            "2027-03-31T11:00:00Z",
            "2027-04-30T11:00:00Z"
        ]
    );
}

#[test]
fn it_ends_with_the_day_of_until() {
    let two = dates("daily", "2027-01-01T08:00:00Z", Some("2027-01-03"), 9);
    assert_eq!(two, ["2027-01-02T08:00:00Z", "2027-01-03T08:00:00Z"]);
    let first = at("2027-01-01T08:00:00Z");
    let refused = |every, until, zone| Repeat::new(every, first, until, zone).unwrap_err();
    assert_eq!(
        refused("daily", Some("2026-12-31"), PARIS),
        "until is before the first date"
    );
    assert_eq!(
        refused("daily", Some("soon"), PARIS),
        "until is a date such as 2027-06-30"
    );
    assert_eq!(
        refused("yearly", None, PARIS),
        "repeat is daily, weekly or monthly"
    );
    assert!(refused("daily", None, Some("Europe/Pariss")).contains("such as Europe/Paris"));
}

#[test]
fn one_that_nobody_handles_moves_on_by_itself_and_counts() {
    let item = reminder("daily", "2027-01-01T08:00:00Z", Some("2027-01-05"));
    let now = |text| current(item.clone(), at(text));
    assert_eq!(now("2026-12-31T08:00:00Z"), item);
    assert_eq!(now("2027-01-02T07:59:59Z"), item);
    let third = now("2027-01-03T09:00:00Z");
    assert_eq!(third.due_at, at("2027-01-03T08:00:00Z"));
    assert_eq!((third.occurrence, third.missed()), (3, 2));
    // Read once or twice on the way, it is the same.
    let on_the_way = now("2027-01-02T09:00:00Z");
    assert_eq!(current(on_the_way, at("2027-01-03T09:00:00Z")), third);
    // After its last day it waits there and moves no more.
    let last = now("2027-03-01T00:00:00Z");
    assert_eq!(last.due_at, at("2027-01-05T08:00:00Z"));
    assert_eq!(last.missed(), 4);
}

#[test]
fn the_next_one_is_unread_even_when_the_last_was_acknowledged() {
    let item = reminder("weekly", "2027-01-01T08:00:00Z", None);
    let told = act(&item, Action::Ack, "2027-01-01T09:00:00Z", None);
    assert!(!current(told.clone(), at("2027-01-07T00:00:00Z")).unread(at("2027-01-07T00:00:00Z")));
    let next = current(told, at("2027-01-08T08:00:00Z"));
    assert!(next.unread(at("2027-01-08T08:00:00Z")) && next.missed() == 1);
}

#[test]
fn completing_one_sets_the_next_date_and_the_last_one_is_done() {
    let item = reminder("weekly", "2027-01-01T08:00:00Z", Some("2027-01-15"));
    let late = current(item, at("2027-01-09T10:00:00Z"));
    assert_eq!(late.missed(), 1);
    let claimed = act(&late, Action::Claim, "2027-01-09T10:00:00Z", None);
    // Worked on past the next date, it is still the same one.
    let next = act(&claimed, Action::Complete, "2027-01-09T10:20:00Z", None);
    assert_eq!((next.status.as_str(), next.missed()), ("open", 0));
    assert_eq!(next.due_at, at("2027-01-15T08:00:00Z"));
    assert_eq!(next.outcome.as_deref(), Some("looked"));
    assert!(next.owner.is_none() && next.occurrence == claimed.occurrence + 1);
    let claimed = act(&next, Action::Claim, "2027-01-15T08:00:00Z", None);
    let done = act(&claimed, Action::Complete, "2027-01-15T08:05:00Z", None);
    assert_eq!(done.status, "done");
}

#[test]
fn a_claim_holds_the_date_until_it_ends() {
    let item = reminder("daily", "2027-01-01T08:00:00Z", None);
    let claimed = act(&item, Action::Claim, "2027-01-02T07:50:00Z", None);
    assert_eq!(
        current(claimed.clone(), at("2027-01-02T08:10:00Z")),
        claimed
    );
    let lapsed = current(claimed, at("2027-01-02T08:21:00Z"));
    assert!(lapsed.owner.is_none() && lapsed.due_at == at("2027-01-02T08:00:00Z"));
}

#[test]
fn putting_one_off_moves_that_one_alone() {
    let item = reminder("weekly", "2027-01-01T08:00:00Z", None);
    let claimed = act(&item, Action::Claim, "2027-01-01T09:00:00Z", None);
    let saturday = Some("2027-01-02T08:00:00Z");
    let off = act(&claimed, Action::Snooze, "2027-01-01T09:00:00Z", saturday);
    assert_eq!(off.due_at, at("2027-01-02T08:00:00Z"));
    let next = current(off, at("2027-01-08T08:00:00Z"));
    assert_eq!(next.due_at, at("2027-01-08T08:00:00Z"));
    let far = Some("2027-01-08T08:00:00Z");
    assert_eq!(
        tried(&claimed, Action::Snooze, "2027-01-01T09:00:00Z", far).unwrap_err(),
        "the next one is due 2027-01-08T08:00:00Z already; choose a time before it, or complete this one"
    );
}

#[test]
fn a_rule_is_stored_and_read_back_and_others_keep_their_form() {
    let item = reminder("monthly", "2027-01-31T12:00:00Z", Some("2027-12-31"));
    let text = encode(&item);
    assert_eq!(decode(&text).unwrap(), item);
    assert!(text.contains("\"for\": \"user\"") && text.contains("\"timezone\": \"Europe/Paris\""));
    let plain = InboxMessage {
        repeat: None,
        audience: None,
        ..item
    };
    let plain = encode(&plain);
    assert!(!plain.contains("\"repeat\"") && !plain.contains("\"for\""));
    // A zone this build does not know leaves the reminder at its date.
    let strange = decode(&text.replace("Europe/Paris", "Mars/Base")).unwrap();
    assert_eq!(
        current(strange.clone(), at("2028-01-01T00:00:00Z")),
        strange
    );
    assert!(decode(&text.replace("monthly", "yearly")).is_err());
}
