//! A host for tests, that only keeps the logs, as the server does.

use std::cell::Cell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use super::chain::Given;
use super::keeper::{Added, Adding, Keeper, News};
use super::said::hash;
use crate::chat::host::{Fail, Result};

/// What the server does, in a few lines.
#[derive(Default)]
pub struct Shelf {
    pub entries: Mutex<Vec<Given>>,
    pub asked: AtomicU64,
}

impl Shelf {
    pub fn change(&self, change: impl FnOnce(&mut Vec<Given>)) {
        change(&mut self.entries.lock().unwrap());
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
    fn news(&self, _log: &str, after: u64) -> Result<News> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        let entries = self.entries.lock().unwrap();
        let new = entries.iter().filter(|one| one.number > after);
        Ok(News {
            last: entries.len() as u64,
            // A few at a time, as a large answer ends early.
            entries: new.take(3).map(same).collect(),
        })
    }

    fn add(&self, _log: &str, adding: &Adding<'_>) -> Result<Added> {
        let mut entries = self.entries.lock().unwrap();
        let [new] = adding.entries else {
            panic!("one at a time")
        };
        if let Some(there) = entries.iter().find(|one| one.id == new.id) {
            return Ok(Added::At(there.number));
        }
        let number = entries.len() as u64 + 1;
        if adding.after.is_some_and(|after| after != number - 1) {
            return Ok(Added::Moved);
        }
        for (number, body) in adding.instead {
            entries[*number as usize - 1].body = body.clone();
        }
        entries.push(Given {
            number,
            id: new.id.clone(),
            hash: hash(&new.body),
            body: new.body.clone(),
        });
        Ok(Added::At(number))
    }
}

/// A host whose answers get lost, before or after it stored what came.
pub struct Lossy<'a> {
    pub host: &'a Shelf,
    pub lose: Cell<u32>,
    pub stores: bool,
}

impl Keeper for Lossy<'_> {
    fn news(&self, log: &str, after: u64) -> Result<News> {
        self.host.news(log, after)
    }

    fn add(&self, log: &str, adding: &Adding<'_>) -> Result<Added> {
        if self.lose.get() == 0 {
            return self.host.add(log, adding);
        }
        self.lose.set(self.lose.get() - 1);
        if self.stores {
            self.host.add(log, adding)?;
        }
        Err(Fail::Unreachable)
    }
}
