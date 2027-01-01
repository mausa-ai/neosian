//! Turns from several computers in one log, each computer with files of its own.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::Path;

use super::entry::{Kind, Place, key_number, open};
use super::follow::Error;
use super::history::{History, Turns};
use super::keeper::Keeper;
use super::shelf::{Lossy, Shelf};
use crate::chat::crypto::Key;
use crate::conversation::Error as TurnError;
use crate::conversation::turn_records::{State, TurnRecord, Write};
use crate::store::FileStore;
use crate::testing::Scratch;

const KEYS: &[Key] = &[[1; 32], [2; 32]];

struct Computer {
    home: Scratch,
    files: FileStore,
}

impl Computer {
    fn new(name: &str) -> Self {
        let home = Scratch::new(&format!("history-{name}"));
        let files = FileStore::open(&home.path().join("store")).unwrap();
        files.enable_records().unwrap();
        Self { home, files }
    }

    fn history<'a>(&'a self, host: &'a dyn Keeper) -> History<'a> {
        History {
            kind: Kind::History,
            account: "ada",
            log: "log-2",
            keys: KEYS,
            host,
            held: self.home.path().join("shop.lock"),
            files: Turns {
                files: &self.files,
                read: self.read(),
            },
        }
    }

    fn read(&self) -> std::path::PathBuf {
        self.home.path().join("store/.logs/log-2")
    }

    /// Every file with a conversation in it, byte for byte.
    fn all(&self) -> BTreeMap<String, String> {
        fn walk(folder: &Path, root: &Path, all: &mut BTreeMap<String, String>) {
            for entry in std::fs::read_dir(folder).into_iter().flatten() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, root, all);
                } else {
                    let name = path.strip_prefix(root).unwrap().display().to_string();
                    let text = std::fs::read(&path).unwrap();
                    all.insert(name, String::from_utf8_lossy(&text).into_owned());
                }
            }
        }
        let root = self.home.path().join("store/conversations");
        let mut all = BTreeMap::new();
        walk(&root, &root, &mut all);
        all
    }

    fn holds(&self, text: &str) -> bool {
        self.all().values().any(|one| one.contains(text))
    }

    fn turns(&self, id: &str) -> Vec<(u64, bool)> {
        let turns = self.files.read_turns(id, 0, None).unwrap();
        turns.iter().map(|one| (one.turn, one.redacted)).collect()
    }
}

fn record(seq: u64, text: &str) -> TurnRecord {
    let value = serde_json::json!({
        "seq": seq, "message": seq, "role": "user", "kind": "prompt",
        "content": "text", "chunk": 0, "size": text.len(), "text": text,
    });
    TurnRecord::from_json(&value).unwrap().1
}

fn part(draft: &str, from: u64, texts: &[&str], seal: bool) -> Write {
    let records = texts.iter().zip(from..);
    Write {
        draft: draft.into(),
        records: records.map(|(text, seq)| record(seq, text)).collect(),
        seal,
        stamp: Some("client:laptop".into()),
        ..Write::default()
    }
}

/// Every text that the host could give to somebody with the keys.
fn opened(host: &Shelf) -> String {
    let entries = host.entries.lock().unwrap();
    let text = entries.iter().map(|given| {
        let number = key_number(&given.body).unwrap();
        let place = Place {
            kind: Kind::History,
            account: "ada",
            log: "log-2",
            id: &given.id,
            number: None,
        };
        open(&KEYS[number as usize - 1], &place, &given.body).unwrap() + "\n"
    });
    text.collect()
}

#[test]
fn turns_from_two_computers_stand_in_one_order() {
    let host = Shelf::default();
    let (laptop, desk) = (Computer::new("laptop"), Computer::new("desk"));
    let (one, two) = (laptop.history(&host), desk.history(&host));
    one.write("w-1", part("a", 0, &["from the laptop"], false))
        .unwrap();
    two.write("w-1", part("b", 0, &["from the desk"], false))
        .unwrap();
    let sealed = two.write("w-1", part("b", 1, &["its end"], true)).unwrap();
    assert_eq!(
        (sealed.state, sealed.turn.unwrap().turn),
        (State::Sealed, 1)
    );
    // Without a request in between, the laptop learns of it with its own part.
    let sealed = one
        .write("w-1", part("a", 1, &["also its end"], true))
        .unwrap();
    assert_eq!(sealed.turn.unwrap().turn, 2);
    two.write("w-2", part("c", 0, &["another talk"], true))
        .unwrap();
    for history in [&one, &two] {
        history.refresh().unwrap();
    }
    let phone = Computer::new("phone");
    phone.history(&host).refresh().unwrap();
    assert_eq!(laptop.turns("w-1"), [(1, false), (2, false)]);
    assert!(phone.holds("another talk"));
    assert_eq!(laptop.all(), desk.all());
    assert_eq!(laptop.all(), phone.all());
}

#[test]
fn a_computer_that_stopped_in_between_goes_on_with_the_same_files() {
    let host = Shelf::default();
    let (laptop, desk) = (Computer::new("stop-1"), Computer::new("stop-2"));
    let (one, two) = (laptop.history(&host), desk.history(&host));
    let mut marks = vec![];
    for (seq, text, seal) in [(0, "one", false), (1, "two", false), (2, "three", true)] {
        one.write("w-1", part("a", seq, &[text], seal)).unwrap();
        marks.push(std::fs::read_to_string(laptop.read()).unwrap());
    }
    one.erase("w-1", None, Some(&[1]), Some("cli:ada")).unwrap();
    two.refresh().unwrap();
    // It had applied the last entry, and did not get to say so.
    std::fs::write(laptop.read(), &marks[2]).unwrap();
    one.refresh().unwrap();
    assert_eq!(laptop.all(), desk.all());
    // The same before the turn ended.
    let (host, other) = (Shelf::default(), Computer::new("stop-3"));
    let history = other.history(&host);
    for (seq, seal) in [(0, false), (1, true)] {
        let before = std::fs::read_to_string(other.read()).unwrap_or_default();
        history
            .write("w-1", part("a", seq, &["text"], seal))
            .unwrap();
        let files = other.all();
        std::fs::write(other.read(), before).unwrap();
        history.refresh().unwrap();
        assert_eq!(other.all(), files);
    }
}

#[test]
fn what_the_files_refuse_never_gets_into_the_log() {
    let host = Shelf::default();
    let laptop = Computer::new("no");
    let history = laptop.history(&host);
    history.write("w-1", part("a", 0, &["one"], false)).unwrap();
    for refused in [
        part("a", 5, &["a gap"], false),
        part("a", 0, &["another"], false),
        part("b", 0, &[], true),
    ] {
        let refused = history.write("w-1", refused);
        let is_refusal = matches!(
            refused,
            Err(Error::Turns(
                TurnError::Conversation(_) | TurnError::Value(_)
            ))
        );
        assert!(is_refusal);
    }
    // A question where the draft stands is none of the log's business either.
    let asked = history.write("w-1", part("a", 1, &[], false)).unwrap();
    assert_eq!((asked.state, asked.next_seq), (State::Open, 1));
    assert_eq!(host.entries.lock().unwrap().len(), 1);
}

#[test]
fn erased_turns_are_nowhere_and_the_others_stay() {
    let host = Shelf::default();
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
    two.refresh().unwrap();
    assert_eq!(
        two.erase("w-1", None, Some(&[2, 9]), Some("cli:ada"))
            .unwrap(),
        1
    );
    assert_eq!(
        two.erase("w-1", None, Some(&[2]), Some("cli:ada")).unwrap(),
        0
    );
    one.refresh().unwrap();
    let phone = Computer::new("erase-3");
    phone.history(&host).refresh().unwrap();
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
        let host = Shelf::default();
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
                two.refresh().unwrap();
            }
            one.write("w-1", part("a", seq, &["a secret"], seq == 3))
                .unwrap();
        }
        if read == 4 {
            two.refresh().unwrap();
        }
        one.write("w-1", part("b", 0, &["stays"], true)).unwrap();
        one.erase("w-1", Some(1), None, Some("cli:ada")).unwrap();
        two.refresh().unwrap();
        let phone = Computer::new("middle-3");
        phone.history(&host).refresh().unwrap();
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
    let host = Shelf::default();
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
        computer.history(&host).refresh().unwrap();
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
    let host = Shelf::default();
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
    one.refresh().unwrap();
    let phone = Computer::new("whole-3");
    phone.history(&host).refresh().unwrap();
    for computer in [&laptop, &desk, &phone] {
        assert!(!computer.holds("secret"));
        assert!(computer.holds("stays") && computer.holds("a new one"));
        assert_eq!(computer.turns("w-1"), [(1, true), (2, false)]);
        assert_eq!(computer.all(), laptop.all());
    }
    let text = opened(&host);
    assert!(!text.contains("secret") && text.contains("a new one"));
}

#[test]
fn a_lost_answer_neither_loses_nor_doubles_a_part() {
    for stores in [false, true] {
        let host = Shelf::default();
        let laptop = Computer::new("lost");
        let lossy = Lossy {
            host: &host,
            lose: Cell::new(2),
            stores,
        };
        let history = laptop.history(&lossy);
        let sealed = history.write("w-1", part("a", 0, &["once"], true)).unwrap();
        assert_eq!(sealed.turn.unwrap().turn, 1);
        assert_eq!(host.entries.lock().unwrap().len(), 1);
    }
}

#[test]
fn a_part_that_is_too_large_for_an_entry_is_several() {
    let host = Shelf::default();
    let (laptop, desk) = (Computer::new("large-1"), Computer::new("large-2"));
    let text = "x".repeat(60_000);
    let texts = vec![text.as_str(); 30];
    let whole = Write {
        turn_bytes: Some(30 * 60_000),
        ..part("a", 0, &texts, true)
    };
    let sealed = laptop.history(&host).write("w-1", whole).unwrap();
    assert_eq!(sealed.turn.unwrap().records, 30);
    assert_eq!(host.entries.lock().unwrap().len(), 4);
    desk.history(&host).refresh().unwrap();
    assert_eq!(laptop.all(), desk.all());
}

#[test]
fn many_at_once_lose_nothing() {
    let host = Shelf::default();
    let computers: Vec<_> = (0..3)
        .map(|one| Computer::new(&format!("many-{one}")))
        .collect();
    std::thread::scope(|scope| {
        for (number, computer) in computers.iter().enumerate() {
            for agent in 0..2 {
                let host = &host;
                scope.spawn(move || {
                    let history = computer.history(host);
                    for turn in 0..3 {
                        let draft = format!("d-{number}-{agent}-{turn}");
                        history
                            .write("w-1", part(&draft, 0, &["one"], false))
                            .unwrap();
                        history
                            .write("w-1", part(&draft, 1, &["two"], true))
                            .unwrap();
                    }
                });
            }
        }
    });
    for computer in &computers {
        computer.history(&host).refresh().unwrap();
        assert_eq!(computer.turns("w-1").len(), 18);
        assert_eq!(computer.all(), computers[0].all());
    }
}
