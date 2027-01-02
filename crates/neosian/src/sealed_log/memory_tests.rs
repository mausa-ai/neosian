//! Several computers, each with files of its own, and a host that only keeps the log.

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use super::chain::{Given, Stop};
use super::entry::{Kind, Place, close, key_number, open};
use super::follow::Error;
use super::keeper::{Added, Adding, Keeper, New};
use super::memory::{Documents, Memory};
use super::said::{MemoryChange, Said};
use super::shelf::{Before, Shelf, lossy};
use crate::chat::crypto::Key;
use crate::chat::host::Fail;
use crate::store::error::Error as StoreError;
use crate::store::grammar::Actor;
use crate::store::{Document, FileStore};
use crate::testing::Scratch;

const SCOPE: &str = "workspace:shop";
const KEYS: &[Key] = &[[1; 32], [2; 32]];

struct Computer {
    home: Scratch,
    files: FileStore,
}

impl Computer {
    fn new(name: &str) -> Self {
        let home = Scratch::new(name);
        let files = FileStore::open(&home.path().join("store")).unwrap();
        Self { home, files }
    }

    fn held(&self) -> PathBuf {
        self.home.path().join("shop.lock")
    }

    fn memory<'a>(&'a self, host: &'a dyn Keeper, keys: &'a [Key]) -> Memory<'a> {
        Memory {
            kind: Kind::Memory,
            account: "ada",
            log: "log-1",
            keys: (1..).zip(keys.iter().copied()).collect(),
            generation: 1,
            host,
            held: self.held(),
            files: Documents {
                scope: SCOPE,
                files: &self.files,
            },
        }
    }

    fn read(&self, path: &str) -> Option<Document> {
        self.files.read(SCOPE, path).unwrap()
    }

    /// Every document and every version of it, with times and writers.
    fn all(&self) -> String {
        let paths = ["plan", "notes", "old/plan", "secret"];
        let rows = paths.map(|path| self.files.versions(SCOPE, path, 100).unwrap());
        let documents = paths.map(|path| {
            let found = self.read(path);
            found.map(|one| (one.envelope.version, one.envelope.redacted, one.content))
        });
        format!("{rows:?}\n{documents:?}")
    }
}

fn by(name: &str) -> Actor {
    Actor::stamped(name)
}

fn write(path: &str, text: &str) -> MemoryChange {
    MemoryChange::Write {
        path: path.into(),
        version: 0,
        content: Some(text.into()),
    }
}

fn rename(from: &str, to: &str) -> MemoryChange {
    MemoryChange::Rename {
        from: from.into(),
        to: to.into(),
        version: 0,
        content: None,
    }
}

#[test]
fn two_computers_have_the_same_documents_and_versions() {
    let host = Shelf::with("log-1", Kind::Memory);
    let (laptop, desk) = (Computer::new("log-laptop"), Computer::new("log-desk"));
    let (one, two) = (laptop.memory(&host, KEYS), desk.memory(&host, &KEYS[..1]));
    // The newest key is not on the other computer yet.
    assert_eq!(
        two.change(write("plan", "first"), &by("a:1"), None)
            .unwrap(),
        1
    );
    assert_eq!(
        one.change(write("plan", "second"), &by("b:1"), Some(1))
            .unwrap(),
        2
    );
    let stopped = two.refresh(None).unwrap_err();
    assert!(
        matches!(stopped, Error::Stopped(Stop::Key(2))),
        "{stopped:?}"
    );
    assert_eq!(desk.read("plan").unwrap().content, "first");
    let two = desk.memory(&host, KEYS);
    let rename = rename("plan", "old/plan");
    assert_eq!(two.change(rename, &by("a:1"), None).unwrap(), 1);
    assert_eq!(desk.read("old/plan").unwrap().content, "second");
    let delete = MemoryChange::Delete {
        path: "old/plan".into(),
        version: 0,
    };
    assert_eq!(one.change(delete, &by("b:1"), None).unwrap(), 2);
    for number in 1..=5 {
        let text = format!("note {number}");
        assert_eq!(
            one.change(write("notes", &text), &by("b:1"), None).unwrap(),
            number
        );
    }
    two.refresh(None).unwrap();
    assert_eq!(laptop.all(), desk.all());
    assert!(laptop.all().contains("note 5"));
    // A computer that starts later gets there too, and nothing is asked twice.
    let phone = Computer::new("log-phone");
    phone.memory(&host, KEYS).refresh(None).unwrap();
    assert_eq!(phone.all(), desk.all());
    let asked = host.asked.load(Ordering::Relaxed);
    phone.memory(&host, KEYS).refresh(None).unwrap();
    assert_eq!(host.asked.load(Ordering::Relaxed), asked + 1);
}

#[test]
fn what_the_files_refuse_never_gets_into_the_log() {
    let host = Shelf::with("log-1", Kind::Memory);
    let (laptop, desk) = (Computer::new("log-no-1"), Computer::new("log-no-2"));
    let (one, two) = (laptop.memory(&host, KEYS), desk.memory(&host, KEYS));
    one.change(write("plan", "first"), &by("a:1"), None)
        .unwrap();
    two.change(write("plan", "second"), &by("b:1"), Some(1))
        .unwrap();
    let refused = [
        // It was read before the other computer wrote.
        (write("plan", "lost"), Some(1), "memory_conflict"),
        (write("../plan", "x"), None, "memory_path_invalid"),
        (
            MemoryChange::Delete {
                path: "notes".into(),
                version: 0,
            },
            None,
            "memory_document_not_found",
        ),
    ];
    for (change, expected, code) in refused {
        match one.change(change, &by("a:1"), expected) {
            Err(Error::Store(StoreError::Memory(error))) => assert_eq!(error.code, code),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(host.entries("log-1").len(), 2);
    assert_eq!(laptop.read("plan").unwrap().content, "second");
}

#[test]
fn an_erased_text_is_nowhere_afterwards() {
    let host = Shelf::with("log-1", Kind::Memory);
    let (laptop, desk) = (Computer::new("log-erase-1"), Computer::new("log-erase-2"));
    let (one, two) = (laptop.memory(&host, KEYS), desk.memory(&host, KEYS));
    one.change(write("secret", "a secret"), &by("a:1"), None)
        .unwrap();
    one.change(write("plan", "the plan"), &by("a:1"), None)
        .unwrap();
    two.refresh(None).unwrap();
    one.erase("secret", &by("a:1")).unwrap();
    two.refresh(None).unwrap();
    let phone = Computer::new("log-erase-3");
    phone.memory(&host, KEYS).refresh(None).unwrap();
    for computer in [&laptop, &desk, &phone] {
        let secret = computer.read("secret").unwrap();
        assert!(secret.envelope.redacted);
        assert_eq!(computer.all(), laptop.all());
        assert!(!computer.all().contains("a secret"));
        assert!(computer.all().contains("the plan"));
    }
    // Nor does the host have it any more, for somebody who gets the keys one day.
    for given in &host.entries("log-1") {
        let number = key_number(&given.body).unwrap();
        let place = Place {
            kind: Kind::Memory,
            account: "ada",
            log: "log-1",
            id: &given.id,
            number: given.number,
        };
        let text = open(&KEYS[number as usize - 1], &place, &given.body).unwrap();
        assert!(!text.contains("a secret"));
    }
    // It can be written again, and is a new version.
    assert_eq!(
        two.change(write("secret", "no secret"), &by("b:1"), None)
            .unwrap(),
        2
    );
}

#[test]
fn a_moved_document_is_erased_at_the_one_path_and_stays_at_the_other() {
    for (erased, stays) in [("secret", "plan"), ("plan", "secret")] {
        let host = Shelf::with("log-1", Kind::Memory);
        let laptop = Computer::new("log-moved-1");
        let desk = Computer::new("log-moved-2");
        let (one, two) = (laptop.memory(&host, KEYS), desk.memory(&host, KEYS));
        for text in ["a secret", "a secret", "a longer secret"] {
            one.change(write("secret", text), &by("a:1"), None).unwrap();
            // This one has read only the beginning when the text is erased.
            if text == "a secret" {
                two.refresh(None).unwrap();
            }
        }
        one.change(rename("secret", "plan"), &by("a:1"), None)
            .unwrap();
        one.erase(erased, &by("a:1")).unwrap();
        two.refresh(None).unwrap();
        let phone = Computer::new("log-moved-3");
        phone.memory(&host, KEYS).refresh(None).unwrap();
        for computer in [&laptop, &desk, &phone] {
            let texts = |path| -> Vec<_> {
                let rows = computer.files.versions(SCOPE, path, 100).unwrap();
                rows.into_iter().map(|one| one.content).collect()
            };
            assert!(texts(erased).iter().all(String::is_empty));
            assert!(texts(stays).iter().all(|one| one.contains("secret")));
            assert_eq!(computer.all(), laptop.all());
        }
        let plan = phone.read("plan").unwrap();
        assert_eq!(plan.envelope.redacted, erased == "plan");
        // Erased before it moves, there is no text to take along.
        one.erase(stays, &by("a:1")).unwrap();
        one.change(rename("plan", "notes"), &by("a:1"), None)
            .unwrap();
        let late = Computer::new("log-moved-4");
        late.memory(&host, KEYS).refresh(None).unwrap();
        assert!(late.read("notes").unwrap().envelope.redacted);
        one.refresh(None).unwrap();
        assert_eq!(late.all(), laptop.all());
    }
}

#[test]
fn a_lost_answer_neither_loses_nor_doubles_a_change() {
    for stores in [false, true] {
        let host = Shelf::with("log-1", Kind::Memory);
        let laptop = Computer::new("log-lost");
        let lose = Cell::new(2);
        let lossy = lossy(&host, &lose, stores);
        let memory = laptop.memory(&lossy, KEYS);
        assert_eq!(
            memory
                .change(write("plan", "once"), &by("a:1"), None)
                .unwrap(),
            1
        );
        assert_eq!(host.entries("log-1").len(), 1);
        lose.set(9);
        let lost = memory.change(write("plan", "twice"), &by("a:1"), None);
        match lost {
            Ok(version) => assert!(stores && version == 2),
            Err(Error::Host(Fail::Unreachable)) => assert!(!stores),
            other => panic!("{other:?}"),
        }
        lose.set(0);
        memory.refresh(None).unwrap();
        let versions = 1 + u64::from(stores);
        assert_eq!(laptop.read("plan").unwrap().envelope.version, versions);
    }
}

#[test]
fn nothing_after_a_wrong_entry_is_applied() {
    type Spoil = fn(&mut Vec<Given>);
    let spoils: [Spoil; 4] = [
        |all| drop(all.remove(1)),
        |all| all.swap(1, 2),
        |all| {
            let at = all[1].body.len() - 1;
            all[1].body[at] ^= 1;
        },
        // It says there is more, and does not give it.
        |all| {
            all.truncate(2);
            all[1].number = 7;
        },
    ];
    for spoil in spoils {
        let host = Shelf::with("log-1", Kind::Memory);
        let laptop = Computer::new("log-wrong-1");
        let one = laptop.memory(&host, KEYS);
        for text in ["one", "two", "three"] {
            one.change(write("plan", text), &by("a:1"), None).unwrap();
        }
        host.change("log-1", spoil);
        let desk = Computer::new("log-wrong-2");
        let two = desk.memory(&host, KEYS);
        let stopped = two.refresh(None).unwrap_err();
        assert!(
            matches!(stopped, Error::Stopped(Stop::Wrong)),
            "{stopped:?}"
        );
        assert_eq!(desk.read("plan").unwrap().content, "one");
    }
}

#[test]
fn many_at_once_lose_nothing() {
    let host = Shelf::with("log-1", Kind::Memory);
    let computers: Vec<_> = (0..4)
        .map(|one| Computer::new(&format!("log-many-{one}")))
        .collect();
    std::thread::scope(|scope| {
        for (number, computer) in computers.iter().enumerate() {
            // Two agents on each computer.
            for agent in 0..2 {
                let host = &host;
                scope.spawn(move || {
                    let memory = computer.memory(host, KEYS);
                    for turn in 0..4 {
                        let text = format!("{number}/{agent}/{turn}");
                        memory
                            .change(write("plan", &text), &by("a:1"), None)
                            .unwrap();
                    }
                });
            }
        }
    });
    for computer in &computers {
        computer.memory(&host, KEYS).refresh(None).unwrap();
        assert_eq!(computer.all(), computers[0].all());
        assert_eq!(computer.read("plan").unwrap().envelope.version, 32);
    }
}

#[test]
fn a_host_that_contradicts_itself_is_not_followed() {
    let host = Shelf::with("log-1", Kind::Memory);
    let laptop = Computer::new("log-back");
    let memory = laptop.memory(&host, KEYS);
    for text in ["one", "two", "three"] {
        memory
            .change(write("plan", text), &by("a:1"), None)
            .unwrap();
    }
    // It says that somebody was first, and nobody was.
    let moved = Before {
        host: &host,
        add: |_: &Shelf, _: &str, _: &Adding<'_>| Ok(Added::Moved),
    };
    let refused = laptop
        .memory(&moved, KEYS)
        .change(write("plan", "four"), &by("a:1"), None);
    assert!(matches!(refused, Err(Error::Stopped(Stop::Wrong))));
    // It has less than before, as after it was brought back from a copy.
    host.change("log-1", |all| all.truncate(2));
    for refused in [
        memory.refresh(None),
        memory
            .change(write("plan", "four"), &by("a:1"), None)
            .map(drop),
    ] {
        assert!(matches!(refused, Err(Error::Stopped(Stop::Back))));
    }
    assert_eq!(laptop.read("plan").unwrap().content, "three");
}

#[test]
fn nobody_writes_with_an_older_key_than_the_one_before() {
    let host = Shelf::with("log-1", Kind::Memory);
    let (laptop, removed) = (Computer::new("log-key-1"), Computer::new("log-key-2"));
    let (one, old) = (
        laptop.memory(&host, KEYS),
        removed.memory(&host, &KEYS[..1]),
    );
    old.change(write("plan", "before"), &by("a:1"), None)
        .unwrap();
    one.change(write("plan", "after"), &by("b:1"), None)
        .unwrap();
    // The host gives the computer that was removed the place behind the new key.
    let last = host.entries("log-1").pop().unwrap();
    let said = Said {
        at: crate::store::time::Stamp::now(),
        by: "a:1".into(),
        before: Some(last.hash),
        erased: false,
        change: MemoryChange::Write {
            path: "plan".into(),
            version: 3,
            content: Some("not theirs".into()),
        },
    };
    let place = Place {
        number: 3,
        kind: Kind::Memory,
        account: "ada",
        log: "log-1",
        id: "e-3",
    };
    let new = New {
        id: "e-3".into(),
        body: close(&KEYS[0], 1, &place, &said.text()),
    };
    let adding = Adding {
        after: 2,
        generation: 1,
        entries: &[new],
        instead: &[],
        reminders: Default::default(),
    };
    assert_eq!(host.add("log-1", &adding).unwrap(), Added::At(3));
    let stopped = one.refresh(None);
    assert!(matches!(stopped, Err(Error::Stopped(Stop::Wrong))));
    assert_eq!(laptop.read("plan").unwrap().content, "after");
}
