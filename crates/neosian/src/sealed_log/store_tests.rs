//! The store that commands work with, on several computers of one person.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

use super::chain::Given;
use super::entry::{Kind, index_key};
use super::follow::{self, Keys};
use super::keeper::{Added, Adding, Keeper, Kept, News};
use super::shelf::{Shelf, refused};
use super::store::{Person, SealedStore};
use crate::chat::host::{Fail, Result};
use crate::conversation::Error as TurnError;
use crate::conversation::turn_records::{TurnRecord, Write};
use crate::remote::records::Failure;
use crate::state::State;
use crate::state::records::Fault;
use crate::store::error::Error;
use crate::store::grammar::Actor;
use crate::testing::Scratch;

const SHOP: &str = "workspace:81170953-6bd1-4ff4-aad8-d788daa4e18d";
const TALK: &str = "w-811709536bd14ff4aad8d788daa4e18d-one";

/// A host that can be out of reach, and the person with so many generations of keys.
struct Host {
    shelf: Shelf,
    is_away: AtomicBool,
    generations: AtomicU8,
    /// After so many answers it is out of reach.
    stays: AtomicU64,
    /// How long one answer takes, in milliseconds.
    slow: AtomicU64,
    /// How often a process of its own was asked for.
    started: AtomicU64,
}

#[derive(Clone)]
struct Ada(Arc<Host>);

impl Ada {
    fn new() -> Self {
        Self(Arc::new(Host {
            shelf: Shelf::default(),
            is_away: AtomicBool::new(false),
            generations: AtomicU8::new(1),
            stays: AtomicU64::new(u64::MAX),
            slow: AtomicU64::new(0),
            started: AtomicU64::new(0),
        }))
    }

    fn there(&self) -> Result<&Shelf> {
        match self.0.is_away.load(Ordering::Relaxed) {
            true => Err(Fail::Unreachable),
            false => Ok(&self.0.shelf),
        }
    }

    fn goes(&self, is_away: bool) {
        self.0.is_away.store(is_away, Ordering::Relaxed);
    }

    fn store(&self, home: &Scratch, computer: &str) -> SealedStore {
        let host = Box::new(self.clone());
        SealedStore::new(home.path().join("sealed"), "ada", computer, host)
    }

    fn log(&self, kind: Kind) -> String {
        let logs = self.0.shelf.logs().unwrap().into_iter();
        let mut logs = logs.filter(|one| one.kind == kind.as_str());
        logs.next().unwrap().id
    }

    fn spoil(&self, kind: Kind, spoil: impl FnOnce(&mut Vec<Given>)) {
        self.0.shelf.change(&self.log(kind), spoil);
    }
}

impl Keeper for Ada {
    fn logs(&self) -> Result<Vec<Kept>> {
        self.there()?.logs()
    }
    fn make(&self, log: &str, kind: Kind) -> Result<()> {
        self.there()?.make(log, kind)
    }
    fn remove(&self, log: &str) -> Result<()> {
        self.there()?.remove(log)
    }
    fn news(&self, log: &str, after: u64) -> Result<News> {
        let slow = self.0.slow.load(Ordering::Relaxed);
        std::thread::sleep(std::time::Duration::from_millis(slow));
        let news = self.there()?.news(log, after);
        if self.0.stays.fetch_sub(1, Ordering::Relaxed) == 1 {
            self.goes(true);
        }
        news
    }
    fn add(&self, log: &str, adding: &Adding<'_>) -> Result<Added> {
        let shelf = self.there()?;
        if adding.generation != u32::from(self.0.generations.load(Ordering::Relaxed)) {
            return Err(refused("log_keys_changed"));
        }
        shelf.add(log, adding)
    }
}

impl Person for Ada {
    fn index_keys(&self) -> Result<Keys> {
        self.there()?;
        let all = 1..=self.0.generations.load(Ordering::Relaxed);
        Ok(all
            .map(|one| (u32::from(one), index_key(&[one; 32])))
            .collect())
    }
    fn go_on(&self) {
        self.0.started.fetch_add(1, Ordering::Relaxed);
    }
}

/// As if this computer had last asked some minutes ago.
fn later(home: &Scratch) {
    let all = std::fs::read_dir(home.path().join("sealed")).unwrap();
    for path in all.map(|one| one.unwrap().path()) {
        let what = path.extension().unwrap_or_default();
        if what == "asked" || what == "anew" {
            std::fs::remove_file(path).unwrap();
        }
    }
}

fn holds(home: &Scratch, text: &str) -> bool {
    fn walk(folder: &Path, text: &str) -> bool {
        std::fs::read_dir(folder).unwrap().any(|one| {
            let path = one.unwrap().path();
            match path.is_dir() {
                true => walk(&path, text),
                false => {
                    let held = std::fs::read(&path).unwrap();
                    String::from_utf8_lossy(&held).contains(text)
                }
            }
        })
    }
    walk(home.path(), text)
}

fn by() -> Actor {
    Actor::parse("agent:claude-code").unwrap()
}

fn read(store: &SealedStore, path: &str) -> Option<String> {
    store.read(SHOP, path).unwrap().map(|one| one.content)
}

fn turn(draft: &str, text: &str) -> Write {
    let record = serde_json::json!({
        "seq": 0, "message": 0, "role": "user", "kind": "prompt",
        "content": "text", "chunk": 0, "size": text.len(), "text": text,
    });
    Write {
        draft: draft.into(),
        records: vec![TurnRecord::from_json(&record).unwrap().1],
        seal: true,
        actor: Some("agent:claude-code".into()),
        ..Write::default()
    }
}

#[test]
fn two_computers_in_one_project_know_the_same() {
    let (ada, laptop, desk) = (
        Ada::new(),
        Scratch::new("sealed-1"),
        Scratch::new("sealed-2"),
    );
    let (one, two) = (ada.store(&laptop, "laptop"), ada.store(&desk, "desk"));
    assert_eq!(read(&two, "plan"), None);
    assert_eq!(one.write(SHOP, "plan", "ship it", &by(), None).unwrap(), 1);
    later(&desk);
    assert_eq!(read(&two, "plan").unwrap(), "ship it");
    // Who wrote it, as with a readable account: the person, the computer and the agent.
    let wrote = &two.versions(SHOP, "plan", 9).unwrap()[0];
    assert_eq!(
        wrote.actor.as_deref(),
        Some("p:ada/c:laptop/agent:claude-code")
    );
    // Somebody was faster, and the agent hears of it.
    assert_eq!(two.write(SHOP, "plan", "wait", &by(), Some(1)).unwrap(), 2);
    let late = one.write(SHOP, "plan", "ship it now", &by(), Some(1));
    assert!(matches!(late, Err(Error::Memory(error)) if error.code == "memory_conflict"));
    later(&laptop);
    assert_eq!(read(&one, "plan").unwrap(), "wait");
    assert_eq!(one.every_scope().unwrap(), [SHOP]);
    // The same with what they talked about.
    let sealed = one.write_part(TALK, &turn("a", "hello there")).unwrap();
    assert_eq!(sealed.turn.unwrap().turn, 1);
    assert_eq!(two.last_turn_number(TALK).unwrap(), 1);
    let found = two.read_turns(TALK, 0, None).unwrap();
    assert_eq!(
        found[0].actor.as_deref(),
        Some("p:ada/c:laptop/agent:claude-code")
    );
    for text in ["ship it", "hello there", "claude-code", "plan"] {
        for log in ada.logs().unwrap() {
            let entries = ada.0.shelf.entries(&log.id);
            let is_there = |one: &Given| String::from_utf8_lossy(&one.body).contains(text);
            assert!(!entries.iter().any(is_there));
        }
    }
}

#[test]
fn without_the_host_the_files_answer_and_nothing_is_written() {
    let (ada, laptop, desk) = (Ada::new(), Scratch::new("away-1"), Scratch::new("away-2"));
    let (one, two) = (ada.store(&laptop, "laptop"), ada.store(&desk, "desk"));
    one.write(SHOP, "plan", "ship it", &by(), None).unwrap();
    one.write_part(TALK, &turn("a", "hello")).unwrap();
    ada.goes(true);
    later(&laptop);
    assert_eq!(read(&one, "plan").unwrap(), "ship it");
    assert_eq!(one.last_turn_number(TALK).unwrap(), 1);
    let refused = one.write(SHOP, "plan", "changed", &by(), None);
    assert!(matches!(refused, Err(Error::Io(_))));
    // A computer that has nothing yet does not say that there is nothing.
    assert!(two.read(SHOP, "plan").is_err() && two.last_turn_number(TALK).is_err());
    ada.goes(false);
    later(&laptop);
    assert_eq!(read(&one, "plan").unwrap(), "ship it");
    assert_eq!(read(&two, "plan").unwrap(), "ship it");
}

#[test]
fn files_that_were_changed_are_made_anew() {
    let (ada, laptop, desk) = (Ada::new(), Scratch::new("anew-1"), Scratch::new("anew-2"));
    let (one, two) = (ada.store(&laptop, "laptop"), ada.store(&desk, "desk"));
    one.write(SHOP, "plan", "one", &by(), None).unwrap();
    assert_eq!(read(&two, "plan").unwrap(), "one");
    // Somebody writes into the files themselves.
    let files = desk.path().join("sealed").join(ada.log(Kind::Memory));
    let files = crate::store::FileStore::open(&files).unwrap();
    files.write(SHOP, "plan", "stray", &by(), None).unwrap();
    one.write(SHOP, "plan", "two", &by(), None).unwrap();
    later(&desk);
    assert_eq!(read(&two, "plan").unwrap(), "two");
    assert!(!holds(&desk, "stray"));
    // If it is the host that is wrong, this computer keeps what it has and says so.
    one.write(SHOP, "plan", "three", &by(), None).unwrap();
    ada.spoil(Kind::Memory, |all| {
        let (two, three) = (all[1].body.clone(), all[2].body.clone());
        (all[1].body, all[2].body) = (three, two);
    });
    later(&desk);
    for _ in 0..2 {
        match two.read(SHOP, "plan") {
            Err(Error::Memory(error)) => assert!(error.message.contains("fit together")),
            other => panic!("{:?}", other.map(|one| one.map(|one| one.content)).ok()),
        }
        assert!(holds(&desk, "two"));
    }
}

#[test]
fn a_removed_computer_reads_no_further_and_the_others_go_on() {
    let (ada, laptop, lost) = (Ada::new(), Scratch::new("lost-1"), Scratch::new("lost-2"));
    let (one, two) = (ada.store(&laptop, "laptop"), ada.store(&lost, "lost"));
    one.write(SHOP, "plan", "before", &by(), None).unwrap();
    assert_eq!(read(&two, "plan").unwrap(), "before");
    ada.0.generations.store(2, Ordering::Relaxed);
    // It asked for the keys just now. The host says that there are newer ones.
    one.write(SHOP, "plan", "after", &by(), None).unwrap();
    ada.0.generations.store(1, Ordering::Relaxed);
    later(&lost);
    assert!(two.read(SHOP, "plan").is_err());
    assert!(!holds(&lost, "after"));
    assert!(two.write(SHOP, "mine", "late", &by(), None).is_err());
    // A new computer with all the keys reads it all.
    ada.0.generations.store(2, Ordering::Relaxed);
    let phone = Scratch::new("lost-3");
    assert_eq!(read(&ada.store(&phone, "phone"), "plan").unwrap(), "after");
}

#[test]
fn what_was_erased_is_on_no_computer() {
    let (ada, laptop, desk) = (
        Ada::new(),
        Scratch::new("erased-1"),
        Scratch::new("erased-2"),
    );
    let (one, two) = (ada.store(&laptop, "laptop"), ada.store(&desk, "desk"));
    one.write(SHOP, "plan", "stays", &by(), None).unwrap();
    one.write(SHOP, "keys", "a secret", &by(), None).unwrap();
    one.write_part(TALK, &turn("a", "a secret")).unwrap();
    assert_eq!(read(&two, "keys").unwrap(), "a secret");
    assert_eq!(two.last_turn_number(TALK).unwrap(), 1);
    assert_eq!(one.redact(SHOP, Some("keys"), &by()).unwrap(), 1);
    assert_eq!(one.redact_turns(TALK, None, None, None).unwrap(), 1);
    later(&desk);
    assert_eq!(read(&two, "keys").unwrap(), "");
    assert_eq!(two.last_turn_number(TALK).unwrap(), 1);
    assert!(!holds(&laptop, "a secret") && !holds(&desk, "a secret"));
    // And everything of the project.
    assert_eq!(one.redact(SHOP, None, &by()).unwrap(), 2);
    later(&desk);
    assert_eq!(read(&two, "plan"), None);
    assert!(!holds(&laptop, "stays") && !holds(&desk, "stays"));
}

#[test]
fn a_long_history_comes_while_others_work() {
    let (ada, laptop, desk) = (
        Ada::new(),
        Scratch::new("sealed-long-1"),
        Scratch::new("sealed-long-2"),
    );
    let (one, two) = (ada.store(&laptop, "laptop"), ada.store(&desk, "desk"));
    one.write(SHOP, "plan", "ship it", &by(), None).unwrap();
    for number in 0..30 {
        one.write_part(TALK, &turn(&format!("draft-{number}"), "walnuts"))
            .unwrap();
    }
    // Ten answers of three entries: longer than an agent waits.
    ada.0.slow.store(700, Ordering::Relaxed);
    let coming = |answer: std::result::Result<u64, TurnError>| match answer {
        Err(TurnError::Memory(error)) => (error.code, error.message),
        other => panic!("{other:?}"),
    };
    let (code, said) = coming(two.last_turn_number(TALK));
    assert_eq!(code, super::store::COMING);
    assert!(said.contains(" percent are here"), "{said}");
    assert_eq!(ada.0.started.load(Ordering::Relaxed), 1);
    // Memory does not wait for it.
    assert_eq!(read(&two, "plan").unwrap(), "ship it");
    // A part is no answer, also when the host cannot be asked.
    ada.goes(true);
    assert_eq!(coming(two.last_turn_number(TALK)).0, super::store::COMING);
    ada.goes(false);
    std::thread::scope(|scope| {
        scope.spawn(|| two.fetch().unwrap());
        // Only one fetches, and a turn that ends meanwhile gets in.
        std::thread::sleep(std::time::Duration::from_millis(100));
        two.fetch().unwrap();
        two.write_part(TALK, &turn("draft-desk", "pears")).unwrap();
    });
    ada.goes(true);
    assert_eq!(two.last_turn_number(TALK).unwrap(), 31);
}

fn code(answer: std::result::Result<u64, TurnError>) -> String {
    match answer {
        Err(TurnError::Memory(error)) => error.code.to_string(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_first_load_that_ended_early_is_no_answer() {
    let (ada, laptop, desk) = (
        Ada::new(),
        Scratch::new("sealed-early-1"),
        Scratch::new("sealed-early-2"),
    );
    let (one, two) = (ada.store(&laptop, "laptop"), ada.store(&desk, "desk"));
    for number in 0..10 {
        one.write_part(TALK, &turn(&format!("draft-{number}"), "walnuts"))
            .unwrap();
    }
    // The index has one answer, and the history the other.
    ada.0.stays.store(3, Ordering::Relaxed);
    assert!(matches!(two.last_turn_number(TALK), Err(TurnError::Io(_))));
    later(&desk);
    assert!(holds(&desk, "walnuts"));
    assert_eq!(code(two.last_turn_number(TALK)), super::store::COMING);
    // What is known answers, as old as it is.
    ada.goes(false);
    later(&desk);
    assert_eq!(two.last_turn_number(TALK).unwrap(), 10);
    for number in 10..20 {
        one.write_part(TALK, &turn(&format!("draft-{number}"), "pears"))
            .unwrap();
    }
    ada.0.stays.store(1, Ordering::Relaxed);
    later(&desk);
    assert!(two.last_turn_number(TALK).unwrap() < 20);
}

#[test]
fn old_files_come_back_also_when_the_second_try_was_long() {
    let (ada, laptop, desk) = (
        Ada::new(),
        Scratch::new("sealed-back-1"),
        Scratch::new("sealed-back-2"),
    );
    let (one, two) = (ada.store(&laptop, "laptop"), ada.store(&desk, "desk"));
    let say = |number: u64| {
        let part = turn(&format!("draft-{number}"), "walnuts");
        one.write_part(TALK, &part).unwrap();
    };
    (1..=30).for_each(say);
    two.fetch().unwrap();
    assert_eq!(two.last_turn_number(TALK).unwrap(), 30);
    say(31);
    // The newest entry does not belong there.
    ada.spoil(Kind::History, |all| all[30].body = all[29].body.clone());
    ada.0.slow.store(700, Ordering::Relaxed);
    later(&desk);
    assert_eq!(code(two.last_turn_number(TALK)), super::store::COMING);
    ada.0.slow.store(0, Ordering::Relaxed);
    for _ in 0..2 {
        later(&desk);
        assert!(matches!(two.fetch(), Err(super::follow::Error::Stopped(_))));
    }
    ada.goes(true);
    later(&desk);
    assert_eq!(two.last_turn_number(TALK).unwrap(), 30);
    // Nothing is left beside them.
    let names = std::fs::read_dir(desk.path().join("sealed")).unwrap();
    let mut names = names.map(|one| one.unwrap().file_name().into_string().unwrap());
    assert!(!names.any(|name| name.ends_with(".aside") || name.ends_with(".gone")));
}

#[test]
fn a_computer_that_stopped_while_it_took_in_much_begins_anew() {
    let (ada, laptop, desk) = (
        Ada::new(),
        Scratch::new("sealed-torn-1"),
        Scratch::new("sealed-torn-2"),
    );
    let (one, two) = (ada.store(&laptop, "laptop"), ada.store(&desk, "desk"));
    for number in 0..40 {
        let path = format!("note-{number}");
        one.write(SHOP, &path, "ship it", &by(), None).unwrap();
    }
    assert_eq!(read(&two, "note-7").unwrap(), "ship it");
    let files = desk.path().join("sealed").join(ada.log(Kind::Memory));
    let sign = files.join(".log/loading");
    assert!(!sign.exists());
    // The power failed: a file is missing and nobody knows which.
    std::fs::write(&sign, "").unwrap();
    std::fs::remove_dir_all(files.join("workspace%3A81170953-6bd1-4ff4-aad8-d788daa4e18d"))
        .unwrap();
    later(&desk);
    assert_eq!(read(&two, "note-7").unwrap(), "ship it");
    assert!(!sign.exists());
}

/// A refusal blocks a store for hours, and there is none here.
#[test]
fn a_turn_that_finds_no_logs_any_more_waits_for_the_next_try() {
    let status = |status, code: &str| {
        let code = code.into();
        match Fault::from(follow::Error::Host(Fail::Refused { status, code })) {
            Fault::Remote(Failure::Refused(refusal)) => Some(refusal.status),
            _ => None,
        }
    };
    assert_eq!(status(403, "no_full_encryption"), Some(503));
    assert_eq!(status(403, "machine_credential_revoked"), Some(403));
    assert_eq!(status(413, "logs_full"), Some(413));
}
