//! Turns whose text is taken away, while other computers read and write.

use std::cell::Cell;

use super::entry::{Kind, Place, key_number, open};
use super::history::History;
use super::history_tests::{Computer, KEYS, part};
use super::keeper::{Adding, Keeper};
use super::shelf::{Before, Shelf};
use crate::chat::host::Fail;
use crate::conversation::turn_records::{State, Write};

/// Every text that the host could give to somebody with the keys.
fn opened(host: &Shelf) -> String {
    let entries = host.entries("log-2").into_iter();
    let text = entries.map(|given| {
        let number = key_number(&given.body).unwrap();
        let place = Place {
            kind: Kind::History,
            account: "ada",
            log: "log-2",
            id: &given.id,
            number: given.number,
        };
        open(&KEYS[number as usize - 1], &place, &given.body).unwrap() + "\n"
    });
    text.collect()
}

#[test]
fn erased_turns_are_nowhere_and_the_others_stay() {
    let host = Shelf::with("log-2", Kind::History);
    let (laptop, desk) = (Computer::new("erase-1"), Computer::new("erase-2"));
    let (one, two) = (laptop.history(&host), desk.history(&host));
    for (draft, text) in [("a", "stays"), ("b", "a secret"), ("c", "stays too")] {
        one.write("w-1", part(draft, 0, &[text], false)).unwrap();
        one.write("w-1", part(draft, 1, &[text, text], false))
            .unwrap();
        one.write("w-1", part(draft, 3, &[text], true)).unwrap();
    }
    one.write("w-2", part("b", 0, &["not that secret"], true))
        .unwrap();
    two.refresh(None).unwrap();
    assert_eq!(
        two.erase("w-1", None, Some(&[2, 9]), Some("cli:ada"))
            .unwrap(),
        1
    );
    assert_eq!(
        two.erase("w-1", None, Some(&[2]), Some("cli:ada")).unwrap(),
        0
    );
    one.refresh(None).unwrap();
    let phone = Computer::new("erase-3");
    phone.history(&host).refresh(None).unwrap();
    for computer in [&laptop, &desk, &phone] {
        assert!(!computer.holds("a secret") && computer.holds("not that secret"));
        assert_eq!(computer.turns("w-1"), [(1, false), (2, true), (3, false)]);
        assert_eq!(computer.all(), laptop.all());
    }
    let text = opened(&host);
    assert!(!text.contains("a secret") && text.contains("stays too"));
}

#[test]
fn a_computer_in_the_middle_of_an_erased_turn_gets_there_too() {
    // How many of the four parts it has read when the turn is erased.
    for read in 0..=4 {
        let host = Shelf::with("log-2", Kind::History);
        let laptop = Computer::new("middle-1");
        let desk = Computer::new("middle-2");
        let (one, two) = (laptop.history(&host), desk.history(&host));
        let long = Write {
            turn_bytes: Some(4 * 8),
            actor: Some("agent:first".into()),
            ..part("a", 0, &["a secret"], false)
        };
        one.write("w-1", long).unwrap();
        for seq in 1..4 {
            if read == seq {
                two.refresh(None).unwrap();
            }
            one.write("w-1", part("a", seq, &["a secret"], seq == 3))
                .unwrap();
        }
        if read == 4 {
            two.refresh(None).unwrap();
        }
        one.write("w-1", part("b", 0, &["stays"], true)).unwrap();
        one.erase("w-1", Some(1), None, Some("cli:ada")).unwrap();
        two.refresh(None).unwrap();
        let phone = Computer::new("middle-3");
        phone.history(&host).refresh(None).unwrap();
        for computer in [&laptop, &desk, &phone] {
            assert!(!computer.holds("a secret"));
            assert_eq!(computer.turns("w-1"), [(1, true), (2, false)]);
            assert_eq!(computer.all(), laptop.all(), "after {read} parts");
        }
        assert!(!opened(&host).contains("a secret"));
    }
}

#[test]
fn erasing_while_others_write_leaves_the_same_files_everywhere() {
    let host = Shelf::with("log-2", Kind::History);
    let (laptop, desk) = (Computer::new("busy-1"), Computer::new("busy-2"));
    std::thread::scope(|scope| {
        for computer in [&laptop, &desk] {
            let host = &host;
            scope.spawn(move || {
                let history = computer.history(host);
                for turn in 0..8 {
                    let draft = format!("d-{turn}");
                    let id = ["w-1", "w-2"][turn % 2];
                    let _ = history.write(id, part(&draft, 0, &["mango"], false));
                    let _ = history.write(id, part(&draft, 1, &["kiwi"], true));
                    if turn % 3 == 2 {
                        history.erase("w-1", None, None, None).unwrap();
                        history.erase("w-2", Some(2), None, None).unwrap();
                    }
                }
            });
        }
    });
    let phone = Computer::new("busy-3");
    for computer in [&laptop, &desk, &phone] {
        computer.history(&host).refresh(None).unwrap();
        assert_eq!(computer.all(), laptop.all());
    }
    laptop
        .history(&host)
        .erase("w-1", None, None, None)
        .unwrap();
    laptop
        .history(&host)
        .erase("w-2", None, None, None)
        .unwrap();
    let text = opened(&host);
    assert!(!text.contains("mango") && !text.contains("kiwi"), "{text}");
}

#[test]
fn a_whole_conversation_is_erased_with_what_was_open() {
    let host = Shelf::with("log-2", Kind::History);
    let (laptop, desk) = (Computer::new("whole-1"), Computer::new("whole-2"));
    let (one, two) = (laptop.history(&host), desk.history(&host));
    one.write("w-1", part("a", 0, &["a secret"], true)).unwrap();
    two.write("w-1", part("b", 0, &["an open secret"], false))
        .unwrap();
    one.write("w-2", part("a", 0, &["stays"], true)).unwrap();
    assert_eq!(one.erase("w-1", None, None, None).unwrap(), 1);
    // It can go on, and that is not erased by looking once more.
    two.write("w-1", part("d", 0, &["a new one"], true))
        .unwrap();
    one.refresh(None).unwrap();
    let phone = Computer::new("whole-3");
    phone.history(&host).refresh(None).unwrap();
    for computer in [&laptop, &desk, &phone] {
        assert!(!computer.holds("secret"));
        assert!(computer.holds("stays") && computer.holds("a new one"));
        assert_eq!(computer.turns("w-1"), [(1, true), (2, false)]);
        assert_eq!(computer.all(), laptop.all());
    }
    let text = opened(&host);
    assert!(!text.contains("secret") && text.contains("a new one"));
}

/// Two turns, one that was given up, and one that is still open.
fn talk(history: &History<'_>) {
    for (draft, text) in [("a", "stays"), ("b", "a secret"), ("c", "a secret")] {
        for seq in 0..4 {
            history
                .write("w-1", part(draft, seq, &[text], seq == 3))
                .unwrap();
        }
    }
    for seq in 0..2 {
        history
            .write("w-1", part("x", seq, &["a secret"], false))
            .unwrap();
    }
    let up = Write {
        discard: true,
        ..part("x", 0, &[], false)
    };
    assert_eq!(history.write("w-1", up).unwrap().state, State::Discarded);
    history
        .write("w-1", part("y", 0, &["is open"], false))
        .unwrap();
}

#[test]
fn erasing_can_stop_after_any_request_and_every_computer_has_the_same() {
    for (is_whole, stop) in (0..8).map(|one| (one % 2 == 0, one / 2)) {
        let host = Shelf::with("log-2", Kind::History);
        let laptop = Computer::new("rounds-1");
        let desk = Computer::new("rounds-2");
        talk(&laptop.history(&host));
        desk.history(&host).refresh(None).unwrap();
        let turns: Option<&[i64]> = (!is_whole).then_some(&[2, 3]);
        let count = if is_whole { 3 } else { 2 };
        let requests = Cell::new(0);
        let stops = Before {
            host: &host,
            add: |host: &Shelf, log: &str, adding: &Adding<'_>| {
                if requests.get() == stop {
                    return Err(Fail::said("unreachable"));
                }
                requests.set(requests.get() + 1);
                let added = host.add(log, adding)?;
                // Somebody reads right now, and another one goes on with their turn.
                let phone = Computer::new("rounds-3");
                phone.history(host).refresh(None).unwrap();
                desk.history(host).refresh(None).unwrap();
                assert_eq!(phone.all(), desk.all(), "after {} requests", requests.get());
                if requests.get() == 1 {
                    let more = part("y", 1, &["still open"], false);
                    let more = desk.history(host).write("w-1", more);
                    assert_eq!(more.is_err(), is_whole);
                }
                Ok(added)
            },
        };
        let erased = laptop.history(&stops).erase("w-1", None, turns, None);
        // All is erased with the first request, and the rest clears the log.
        let phone = Computer::new("rounds-4");
        if let Ok(erased) = erased {
            assert_eq!((erased, stop), (count, 3));
        } else {
            let again = phone.history(&host).erase("w-1", None, turns, None);
            assert!([0, count].contains(&again.unwrap()));
        }
        let text = opened(&host);
        assert!(!text.contains("a secret"));
        for computer in [&laptop, &desk, &phone] {
            computer.history(&host).refresh(None).unwrap();
            assert!(!computer.holds("a secret"));
            assert_eq!(computer.holds("stays"), !is_whole);
            assert_eq!(computer.holds("is open"), !is_whole);
            assert_eq!(computer.turns("w-1"), [(1, is_whole), (2, true), (3, true)]);
            assert_eq!(computer.all(), laptop.all());
        }
        for (kept, is_there) in [("stays", true), ("is open", true), ("still open", stop > 0)] {
            assert_eq!(text.contains(kept), is_there && !is_whole);
        }
    }
}
