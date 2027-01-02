//! Logs that another program made from the design alone, and what is wrong with others.

use serde::Deserialize;
use serde_json::Value;

use super::chain::{At, Given, Log, Stop};
use super::entry::{Kind, close, index_key, key_number, open};
use super::names::Names;
use super::said::{Change, HistoryChange, IndexChange, MemoryChange, Said, hash};
use crate::chat::crypto::{Key, key, unb64};

#[derive(Deserialize)]
struct Examples {
    account: String,
    seeds: Vec<String>,
    names: NameExamples,
    logs: Vec<Example>,
    wrong: Vec<Wrong>,
}

/// Each name or fingerprint with what it becomes.
#[derive(Deserialize)]
struct NameExamples {
    key: String,
    sealed: std::collections::BTreeMap<String, String>,
    repositories: std::collections::BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Example {
    kind: String,
    id: String,
    keys: std::collections::BTreeMap<u32, String>,
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
struct Wrong {
    why: String,
    kind: String,
    after: usize,
    next: Entry,
}

#[derive(Deserialize)]
struct Entry {
    number: u64,
    id: String,
    hash: String,
    body: String,
    text: Option<String>,
}

impl Entry {
    fn given(&self) -> Given {
        Given {
            number: self.number,
            id: self.id.clone(),
            hash: self.hash.clone(),
            body: unb64(&self.body).unwrap(),
        }
    }
}

impl Example {
    fn log<'a>(&'a self, account: &'a str) -> Log<'a> {
        let kinds = [Kind::Index, Kind::Memory, Kind::History];
        let kind = kinds.into_iter().find(|one| one.as_str() == self.kind);
        Log {
            kind: kind.unwrap(),
            account,
            id: &self.id,
        }
    }

    fn key(&self, number: u32) -> Option<Key> {
        self.keys.get(&number).map(|one| key(one).unwrap())
    }
}

#[test]
fn names_are_sealed_as_every_implementation_does_it() {
    let said = examples().names;
    let names = Names::new(key(&said.key).unwrap());
    for (name, sealed) in &said.sealed {
        assert_eq!(names.seal(name).as_ref(), Some(sealed));
        assert_eq!(names.open(sealed).as_ref(), Some(name));
    }
    for (plain, mixed) in &said.repositories {
        assert_eq!(names.fingerprint(plain), *mixed);
    }
}

fn examples() -> Examples {
    serde_json::from_str(include_str!("examples.json")).unwrap()
}

/// Read all of a log, and write each entry again with the same words.
fn read<C: Change>(all: &Examples, example: &Example) -> Vec<Said<C>> {
    let log = example.log(&all.account);
    let mut at = At::default();
    let read = |entry: &Entry| {
        let given = entry.given();
        let said = log.next(&mut at, &given, |number| example.key(number));
        let said: Said<C> = said.unwrap();
        let text = entry.text.as_ref().unwrap();
        let value = |text: &str| serde_json::from_str::<Value>(text).unwrap();
        assert_eq!(value(&said.text()), value(text));
        let (place, number) = (
            log.place(&entry.id, entry.number),
            key_number(&given.body).unwrap(),
        );
        let key = example.key(number).unwrap();
        let again = close(&key, number, &place, text);
        assert_eq!(open(&key, &place, &again).unwrap(), *text);
        said
    };
    let all = example.entries.iter().map(read).collect();
    let last = example.entries.last().unwrap();
    let hash = Some(last.hash.clone());
    assert_eq!((at.number, at.hash, at.key), (last.number, hash, 2));
    all
}

#[test]
fn logs_of_another_program_say_what_it_wrote() {
    let all = examples();
    let [index, memory, history] = &all.logs[..] else {
        panic!("three logs")
    };
    for (seed, number) in all.seeds.iter().zip(1..) {
        let own = index_key(&key(seed).unwrap());
        assert_eq!(index.key(number), Some(own));
    }
    let said = read::<IndexChange>(&all, index);
    let keys: Vec<_> = said
        .iter()
        .filter_map(|one| match &one.change {
            IndexChange::Key { log, number, key } => Some((log, *number, key)),
            _ => None,
        })
        .collect();
    for (log, number, key) in &keys {
        let of = all.logs.iter().find(|one| one.id == **log).unwrap();
        assert_eq!(&&of.keys[number], key);
    }
    assert_eq!(keys.len(), 4);
    let said = read::<MemoryChange>(&all, memory);
    let erased: Vec<_> = said.iter().map(|one| one.erased).collect();
    assert_eq!(
        erased,
        [false, false, true, false, false, false, false],
        "only the secret is gone"
    );
    let said = read::<HistoryChange>(&all, history);
    let erased: Vec<_> = said.iter().map(|one| one.erased).collect();
    assert_eq!(erased, [false, false, false, true, true, true, false]);
    let said = said[5].change.clone();
    let mut again = said.clone();
    again.forget(true);
    assert_eq!(again, said, "what is left of an erased part");
}

#[test]
fn what_is_wrong_is_not_applied() {
    let all = examples();
    for wrong in &all.wrong {
        let example = all.logs.iter().find(|one| one.kind == wrong.kind).unwrap();
        let log = example.log(&all.account);
        let stops = |at: &mut At, entry: &Entry| -> Option<Stop> {
            let (given, key_of) = (entry.given(), |number| example.key(number));
            match log.kind {
                Kind::Index => log.next::<IndexChange>(at, &given, key_of).err(),
                Kind::Memory => log.next::<MemoryChange>(at, &given, key_of).err(),
                Kind::History => log.next::<HistoryChange>(at, &given, key_of).err(),
            }
        };
        let mut at = At::default();
        for entry in &example.entries[..wrong.after] {
            assert_eq!(stops(&mut at, entry), None, "{}", wrong.why);
        }
        let before = at.clone();
        let newer = ["an unknown change", "a later version"].contains(&wrong.why.as_str());
        let why = if newer { Stop::Newer } else { Stop::Wrong };
        let stop = stops(&mut at, &wrong.next);
        assert_eq!(stop, Some(why), "{} in {}", wrong.why, wrong.kind);
        assert_eq!(at, before);
    }
    assert!(all.wrong.len() > 40);
}

#[test]
fn a_computer_without_the_newest_key_is_told_which() {
    let all = examples();
    let memory = &all.logs[1];
    let log = memory.log(&all.account);
    let mut at = At::default();
    let stopped = memory.entries.iter().find_map(|entry| {
        let old = |number| memory.key(number).filter(|_| number == 1);
        log.next::<MemoryChange>(&mut at, &entry.given(), old).err()
    });
    assert_eq!((stopped, at.number), (Some(Stop::Key(2)), 5));
}

#[test]
fn a_body_says_little_by_its_length() {
    let (key, log) = (
        [7; 32],
        Log {
            kind: Kind::History,
            account: "a",
            id: "l",
        },
    );
    let place = log.place("e", 1);
    let length = |text: &str| close(&key, 1, &place, text).len();
    assert_eq!(length(""), length("yes"));
    // Words that do not compress.
    let words = |count: u32| -> String { (0..count).map(|one| hash(&one.to_be_bytes())).collect() };
    let lengths: std::collections::BTreeSet<_> =
        (200..300).map(|one| length(&words(one))).collect();
    assert!(lengths.len() < 20, "{lengths:?}");
    let text = words(3_000);
    assert!(length(&text) < text.len() * 9 / 10);
}
