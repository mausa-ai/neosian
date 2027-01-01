//! One log as this computer follows it: what other computers added is applied to the files
//! here, in order and once, and what this one adds goes the same way.

use std::fs::File;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::chain::{At, Given, Log, Stop};
use super::entry::{Kind, close};
use super::keeper::{Added, Adding, Keeper, New};
use super::said::{Change, Said, hash};
use crate::chat::crypto::Key;
use crate::chat::host::Fail;
use crate::conversation::Error as TurnError;
use crate::store::error::Error as StoreError;
use crate::store::lock;

/// Why a log was not read or added to.
#[derive(Debug)]
pub enum Error {
    /// The file store refused it, as it refuses the same without a log.
    Store(StoreError),
    Turns(TurnError),
    /// The host did not answer, or refused.
    Host(Fail),
    /// An entry that cannot be applied.
    Stopped(Stop),
}

impl From<StoreError> for Error {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<TurnError> for Error {
    fn from(error: TurnError) -> Self {
        Self::Turns(error)
    }
}

impl From<Fail> for Error {
    fn from(fail: Fail) -> Self {
        Self::Host(fail)
    }
}

impl From<Stop> for Error {
    fn from(stop: Stop) -> Self {
        Self::Stopped(stop)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// How often a change is sent again when no answer came.
const AGAIN: u32 = 2;

/// How far a log is applied, as it is kept beside the files.
#[derive(Serialize, Deserialize)]
pub struct Read {
    log: String,
    #[serde(flatten)]
    at: At,
}

impl Read {
    pub fn text(&self) -> String {
        serde_json::to_string(self).expect("plain data")
    }
}

/// The files that a log is applied to.
pub trait Files {
    type Change: Change;
    /// What applying answers to whoever made the change.
    type Made;
    /// The words of `Read::text` that were kept last.
    fn read(&self) -> Result<Option<String>>;
    /// Do what an entry says and keep `read`. After a crash in between it is done again.
    fn apply(&self, said: &Said<Self::Change>, read: &Read) -> Result<Self::Made>;
}

pub struct Follow<'a, F> {
    pub kind: Kind,
    pub account: &'a str,
    pub log: &'a str,
    /// The keys of this log by their numbers, the newest last.
    pub keys: &'a [Key],
    pub host: &'a dyn Keeper,
    /// The file that one process at a time holds to go on with this log.
    pub held: PathBuf,
    pub files: F,
}

/// What a writer wants to add at the place that is next.
pub struct Wanted<C> {
    pub said: Said<C>,
    /// The entries whose text goes with it, as they are without.
    pub instead: Vec<(u64, Vec<u8>)>,
}

impl<F: Files> Follow<'_, F> {
    pub fn log(&self) -> Log<'_> {
        Log {
            kind: self.kind,
            account: self.account,
            id: self.log,
        }
    }

    pub fn key(&self, number: u32) -> Option<Key> {
        let at = usize::try_from(number).ok()?.checked_sub(1)?;
        self.keys.get(at).copied()
    }

    pub fn hold(&self) -> Result<File> {
        Ok(lock::acquire(&self.held).map_err(StoreError::from)?)
    }

    fn at(&self) -> Result<At> {
        let read = self.files.read()?;
        let read = read.and_then(|text| serde_json::from_str::<Read>(&text).ok());
        // Another log may have taken the place of the one that was read here.
        let read = read.filter(|read| read.log == self.log);
        Ok(read.map(|read| read.at).unwrap_or_default())
    }

    fn apply(&self, at: &mut At, given: &Given) -> Result<F::Made> {
        let mut next = at.clone();
        let said = self
            .log()
            .next(&mut next, given, |number| self.key(number))?;
        let read = Read {
            log: self.log.into(),
            at: next.clone(),
        };
        let made = self.files.apply(&said, &read)?;
        *at = next;
        Ok(made)
    }

    /// Every entry after `at`, one by one; `false` from `visit` ends it.
    pub fn each(
        &self,
        at: &mut At,
        visit: &mut dyn FnMut(&mut At, &Given) -> Result<bool>,
    ) -> Result<()> {
        loop {
            let news = self.host.news(self.log, at.number)?;
            if news.entries.is_empty() {
                let is_all = news.last <= at.number;
                return is_all.then_some(()).ok_or_else(|| Stop::Wrong.into());
            }
            for given in &news.entries {
                if !visit(at, given)? {
                    return Ok(());
                }
            }
        }
    }

    /// Apply what was added since. If the entry `own` is among it, the host has it
    /// already, and what it made is in the answer.
    pub fn catch_up(&self, _held: &File, own: &str) -> Result<(At, Option<F::Made>)> {
        let (mut at, mut found) = (self.at()?, None);
        self.each(&mut at, &mut |at, given| {
            let made = self.apply(at, given)?;
            if given.id == own {
                found = Some(made);
            }
            Ok(true)
        })?;
        Ok((at, found))
    }

    /// What other computers added since is here afterwards.
    pub fn refresh(&self) -> Result<()> {
        self.catch_up(&self.hold()?, "").map(drop)
    }

    /// Add what `wanted` makes of the place that is next, and apply it. None adds nothing.
    /// With `in_order` it is asked again when another computer was first. Without, the entry
    /// stands wherever it came in.
    pub fn add(
        &self,
        held: &File,
        in_order: bool,
        wanted: &mut dyn FnMut(&At) -> Result<Option<Wanted<F::Change>>>,
    ) -> Result<Option<F::Made>> {
        let id = uuid::Uuid::new_v4().to_string();
        let (log, mut lost) = (self.log(), 0);
        // Where the order does not matter, what others added can wait until they were first.
        let mut is_sent = in_order;
        loop {
            let (mut at, made) = match is_sent {
                true => self.catch_up(held, &id)?,
                false => (self.at()?, None),
            };
            if made.is_some() {
                return Ok(made);
            }
            is_sent = true;
            let Some(Wanted { said, instead }) = wanted(&at)? else {
                return Ok(None);
            };
            let number = at.number + 1;
            let newest = self.keys.last().ok_or(Stop::Key(1))?;
            let place = log.place(&id, number);
            let body = close(newest, self.keys.len() as u32, &place, &said.text());
            let new = New {
                id: id.clone(),
                body,
            };
            let adding = Adding {
                after: in_order.then_some(at.number),
                entries: std::slice::from_ref(&new),
                instead: &instead,
            };
            match self.host.add(self.log, &adding) {
                Ok(Added::At(first)) if first == number => {
                    let given = Given {
                        number,
                        hash: hash(&new.body),
                        id: new.id,
                        body: new.body,
                    };
                    return self.apply(&mut at, &given).map(Some);
                }
                // Others were first, and nobody minds.
                Ok(Added::At(_)) if !in_order => {}
                Ok(Added::At(_)) => return Err(Stop::Wrong.into()),
                Ok(Added::Moved) => {}
                // It may be there or not. What is new says it.
                Err(Fail::Unreachable) if lost < AGAIN => lost += 1,
                Err(fail) => return Err(fail.into()),
            }
        }
    }
}
