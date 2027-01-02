//! Turns from several computers in one log, each computer with files of its own.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::Path;

use super::chain::{Given, Stop};
use super::entry::Kind;
use super::follow::Error;
use super::history::{History, LIMITS, Turns};
use super::keeper::Keeper;
use super::shelf::{Shelf, lossy};
use crate::chat::crypto::Key;
use crate::conversation::Error as TurnError;
use crate::conversation::turn_records::{State, TurnRecord, Write};
use crate::store::FileStore;
use crate::testing::Scratch;

pub const KEYS: &[Key] = &[[1; 32], [2; 32]];

pub struct Computer {
    home: Scratch,
    files: FileStore,
}

impl Computer {
    pub fn new(name: &str) -> Self {
        let home = Scratch::new(&format!("history-{name}"));
        let files = FileStore::open(&home.path().join("store")).unwrap();
        files.enable_records().unwrap();
        Self { home, files }
    }

    pub fn history<'a>(&'a self, host: &'a dyn Keeper) -> History<'a> {
        History {
            kind: Kind::History,
            account: "ada",
            log: "log-2",
            keys: (1..).zip(KEYS.iter().copied()).collect(),
            generation: 1,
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
    pub fn all(&self) -> BTreeMap<String, String> {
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

    pub fn holds(&self, text: &str) -> bool {
        self.all().values().any(|one| one.contains(text))
    }

    pub fn turns(&self, id: &str) -> Vec<(u64, bool)> {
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

pub fn part(draft: &str, from: u64, texts: &[&str], seal: bool) -> Write {
    let records = texts.iter().zip(from..);
    Write {
        draft: draft.into(),
        records: records.map(|(text, seq)| record(seq, text)).collect(),
        seal,
        stamp: Some("client:laptop".into()),
        ..Write::default()
    }
}

#[test]
fn turns_from_two_computers_stand_in_one_order() {
    let host = Shelf::with("log-2", Kind::History);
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
        history.refresh(None).unwrap();
    }
    let phone = Computer::new("phone");
    phone.history(&host).refresh(None).unwrap();
    assert_eq!(laptop.turns("w-1"), [(1, false), (2, false)]);
    assert!(phone.holds("another talk"));
    assert_eq!(laptop.all(), desk.all());
    assert_eq!(laptop.all(), phone.all());
}

#[test]
fn a_computer_that_stopped_in_between_goes_on_with_the_same_files() {
    let host = Shelf::with("log-2", Kind::History);
    let (laptop, desk) = (Computer::new("stop-1"), Computer::new("stop-2"));
    let (one, two) = (laptop.history(&host), desk.history(&host));
    let mut marks = vec![];
    for (seq, text, seal) in [(0, "one", false), (1, "two", false), (2, "three", true)] {
        one.write("w-1", part("a", seq, &[text], seal)).unwrap();
        marks.push(std::fs::read_to_string(laptop.read()).unwrap());
    }
    one.erase("w-1", None, Some(&[1]), Some("cli:ada")).unwrap();
    two.refresh(None).unwrap();
    // It had applied the last entry, and did not get to say so.
    std::fs::write(laptop.read(), &marks[2]).unwrap();
    one.refresh(None).unwrap();
    assert_eq!(laptop.all(), desk.all());
    // The same before the turn ended.
    let (host, other) = (Shelf::with("log-2", Kind::History), Computer::new("stop-3"));
    let history = other.history(&host);
    for (seq, seal) in [(0, false), (1, true)] {
        let before = std::fs::read_to_string(other.read()).unwrap_or_default();
        history
            .write("w-1", part("a", seq, &["text"], seal))
            .unwrap();
        let files = other.all();
        std::fs::write(other.read(), before).unwrap();
        history.refresh(None).unwrap();
        assert_eq!(other.all(), files);
    }
}

#[test]
fn what_the_files_refuse_never_gets_into_the_log() {
    let host = Shelf::with("log-2", Kind::History);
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
    assert_eq!(host.entries("log-2").len(), 1);
}

#[test]
fn a_lost_answer_neither_loses_nor_doubles_a_part() {
    for stores in [false, true] {
        let host = Shelf::with("log-2", Kind::History);
        let laptop = Computer::new("lost");
        let lose = Cell::new(2);
        let lossy = lossy(&host, &lose, stores);
        let history = laptop.history(&lossy);
        let sealed = history.write("w-1", part("a", 0, &["once"], true)).unwrap();
        assert_eq!(sealed.turn.unwrap().turn, 1);
        assert_eq!(host.entries("log-2").len(), 1);
    }
}

#[test]
fn a_part_that_is_too_large_for_an_entry_is_several() {
    let host = Shelf::with("log-2", Kind::History);
    let (laptop, desk) = (Computer::new("large-1"), Computer::new("large-2"));
    let text = "x".repeat(60_000);
    let texts = vec![text.as_str(); 30];
    let whole = Write {
        turn_bytes: Some(30 * 60_000),
        ..part("a", 0, &texts, true)
    };
    let sealed = laptop.history(&host).write("w-1", whole).unwrap();
    assert_eq!(sealed.turn.unwrap().records, 30);
    assert_eq!(host.entries("log-2").len(), 4);
    desk.history(&host).refresh(None).unwrap();
    assert_eq!(laptop.all(), desk.all());
}

#[test]
fn many_at_once_lose_nothing() {
    let host = Shelf::with("log-2", Kind::History);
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
        computer.history(&host).refresh(None).unwrap();
        assert_eq!(computer.turns("w-1").len(), 18);
        assert_eq!(computer.all(), computers[0].all());
    }
}

#[test]
fn a_part_that_is_left_out_or_given_twice_is_noticed() {
    type Spoil = fn(&mut Vec<Given>);
    let spoils: [Spoil; 3] = [
        // The end of the first turn: every turn after it would have another number.
        |all| {
            all.remove(1);
            (1..).zip(all).for_each(|(number, one)| one.number = number);
        },
        // That all was erased, once more behind what came since.
        |all| {
            let erased = &all[2];
            let again = Given {
                number: 6,
                id: erased.id.clone(),
                hash: erased.hash.clone(),
                body: erased.body.clone(),
            };
            all.push(again);
        },
        |all| all.swap(3, 4),
    ];
    for spoil in spoils {
        let host = Shelf::with("log-2", Kind::History);
        let laptop = Computer::new("spoilt-1");
        let history = laptop.history(&host);
        history.write("w-1", part("a", 0, &["one"], false)).unwrap();
        history.write("w-1", part("a", 1, &["two"], true)).unwrap();
        history.erase("w-1", None, None, None).unwrap();
        for draft in ["b", "c"] {
            history
                .write("w-1", part(draft, 0, &["new"], true))
                .unwrap();
        }
        host.change("log-2", spoil);
        let desk = Computer::new("spoilt-2");
        let stopped = desk.history(&host).refresh(None);
        assert!(matches!(stopped, Err(Error::Stopped(Stop::Wrong))));
    }
}

#[test]
fn files_that_are_not_the_same_are_not_gone_on_with() {
    let host = Shelf::with("log-2", Kind::History);
    let (laptop, desk) = (Computer::new("other-1"), Computer::new("other-2"));
    let (one, two) = (laptop.history(&host), desk.history(&host));
    one.write("w-1", part("a", 0, &["one"], true)).unwrap();
    two.refresh(None).unwrap();
    // A turn that no log knows of.
    desk.files
        .write_records("w-1", part("z", 0, &["stray"], true), &LIMITS)
        .unwrap();
    one.write("w-1", part("b", 0, &["two"], true)).unwrap();
    let stopped = two.refresh(None);
    assert!(matches!(stopped, Err(Error::Stopped(Stop::Wrong))));
}

#[test]
fn what_is_there_already_is_not_added_again() {
    let host = Shelf::with("log-2", Kind::History);
    let laptop = Computer::new("twice");
    let history = laptop.history(&host);
    for _ in 0..2 {
        history.write("w-1", part("a", 0, &["one"], false)).unwrap();
    }
    for _ in 0..2 {
        let sealed = history.write("w-1", part("a", 0, &["one", "two"], true));
        assert_eq!(sealed.unwrap().turn.unwrap().turn, 1);
    }
    assert_eq!(host.entries("log-2").len(), 2);
}
