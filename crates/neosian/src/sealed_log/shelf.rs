//! A host for tests, that only keeps the logs, as the server does.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use super::chain::Given;
use super::entry::Kind;
use super::keeper::{Added, Adding, Keeper, Kept, New, News};
use super::said::hash;
use crate::chat::host::{Fail, Result};

/// What the server does, in a few lines.
pub struct Shelf {
    /// How many entries an answer has at most, as a large one ends early.
    pub few: AtomicUsize,
    logs: Mutex<BTreeMap<String, Stored>>,
    pub asked: AtomicU64,
}

struct Stored {
    kind: Kind,
    entries: Vec<Given>,
}

pub fn refused(code: &str) -> Fail {
    Fail::Refused {
        status: 409,
        code: code.into(),
    }
}

impl Default for Shelf {
    fn default() -> Self {
        Self {
            few: AtomicUsize::new(3),
            logs: Mutex::default(),
            asked: AtomicU64::new(0),
        }
    }
}

impl Shelf {
    /// A host that has one log already.
    pub fn with(log: &str, kind: Kind) -> Self {
        let shelf = Self::default();
        shelf.make(log, kind).unwrap();
        shelf
    }

    fn all(&self) -> MutexGuard<'_, BTreeMap<String, Stored>> {
        self.logs.lock().unwrap()
    }

    pub fn change(&self, log: &str, change: impl FnOnce(&mut Vec<Given>)) {
        change(&mut self.all().get_mut(log).unwrap().entries);
    }

    /// The entries of a log, as they are now.
    pub fn entries(&self, log: &str) -> Vec<Given> {
        self.all()[log].entries.iter().map(same).collect()
    }
}

fn same(one: &Given) -> Given {
    Given {
        number: one.number,
        id: one.id.clone(),
        hash: one.hash.clone(),
        body: one.body.clone(),
    }
}

impl Keeper for Shelf {
    fn logs(&self) -> Result<Vec<Kept>> {
        let all = self.all();
        let all = all.iter().map(|(id, one)| Kept {
            id: id.clone(),
            kind: one.kind.as_str().into(),
        });
        Ok(all.collect())
    }

    fn make(&self, log: &str, kind: Kind) -> Result<()> {
        let mut all = self.all();
        if kind == Kind::Index && all.values().any(|one| one.kind == kind) {
            return Err(refused("log_taken"));
        }
        let entries = vec![];
        all.entry(log.into()).or_insert(Stored { kind, entries });
        Ok(())
    }

    fn remove(&self, log: &str) -> Result<()> {
        self.all().remove(log);
        Ok(())
    }

    fn news(&self, log: &str, after: u64) -> Result<News> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        let all = self.all();
        let entries = &all
            .get(log)
            .ok_or_else(|| refused("log_not_found"))?
            .entries;
        let new = entries.iter().filter(|one| one.number > after);
        Ok(News {
            last: entries.len() as u64,
            entries: new
                .take(self.few.load(Ordering::Relaxed))
                .map(same)
                .collect(),
        })
    }

    fn add(&self, log: &str, adding: &Adding<'_>) -> Result<Added> {
        let mut all = self.all();
        let stored = all.get_mut(log).ok_or_else(|| refused("log_not_found"))?;
        let entries = &mut stored.entries;
        let [New { id, body }] = adding.entries else {
            panic!("one at a time")
        };
        let is_there = entries.iter().any(|one| one.id == *id);
        if is_there || adding.after != entries.len() as u64 {
            return Ok(Added::Moved);
        }
        for (number, body) in adding.instead {
            entries[*number as usize - 1].body = body.clone();
        }
        let number = adding.after + 1;
        entries.push(Given {
            number,
            id: id.clone(),
            hash: hash(body),
            body: body.clone(),
        });
        Ok(Added::At(number))
    }
}

/// A host in front of another, where `add` goes wrong or something happens after it.
pub struct Before<'a, F> {
    pub host: &'a Shelf,
    pub add: F,
}

impl<F: Fn(&Shelf, &str, &Adding<'_>) -> Result<Added>> Keeper for Before<'_, F> {
    fn logs(&self) -> Result<Vec<Kept>> {
        self.host.logs()
    }

    fn make(&self, log: &str, kind: Kind) -> Result<()> {
        self.host.make(log, kind)
    }

    fn remove(&self, log: &str) -> Result<()> {
        self.host.remove(log)
    }

    fn news(&self, log: &str, after: u64) -> Result<News> {
        self.host.news(log, after)
    }

    fn add(&self, log: &str, adding: &Adding<'_>) -> Result<Added> {
        (self.add)(self.host, log, adding)
    }
}

/// A host whose next answers get lost, after it stored what came or before.
pub fn lossy<'a>(
    host: &'a Shelf,
    lose: &'a Cell<u32>,
    stores: bool,
) -> Before<'a, impl Fn(&Shelf, &str, &Adding<'_>) -> Result<Added> + 'a> {
    let add = move |host: &Shelf, log: &str, adding: &Adding<'_>| {
        if lose.get() == 0 {
            return host.add(log, adding);
        }
        lose.set(lose.get() - 1);
        if stores {
            host.add(log, adding)?;
        }
        Err(Fail::Unreachable)
    };
    Before { host, add }
}
