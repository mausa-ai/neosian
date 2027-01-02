//! One log as this computer follows it: what other computers added is applied to the files
//! here, in order and once, and what this one adds goes the same way.

use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use super::chain::{At, Given, Log, Stop};
use super::entry::{Kind, close};
use super::keeper::{Added, Adding, BODY, Keeper, New, News};
use super::said::{Change, Said, hash};
use super::words::say;
use crate::chat::crypto::Key;
use crate::chat::host::Fail;
use crate::conversation::Error as TurnError;
use crate::store::error::{Error as StoreError, MemoryError};
use crate::store::fileio::{put_sign, remove_file, together};
use crate::store::{FileStore, lock};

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
    /// The log is long and not all of it is on this computer yet: so many of a hundred
    /// entries, where that is known.
    Coming(Option<u64>),
    /// The computer stopped while it took in much at once. The files may miss anything.
    Torn,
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

/// More entries than this are on the disk only together.
const MANY: u64 = 32;

/// How often a change is sent again when no answer came.
const AGAIN: u32 = 2;

/// The keys of a log by their numbers.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Keys(BTreeMap<u32, Key>);

impl Keys {
    pub fn get(&self, number: u32) -> Option<Key> {
        self.0.get(&number).copied()
    }

    /// The one to write with.
    pub fn newest(&self) -> Option<(u32, Key)> {
        self.0.last_key_value().map(|(number, key)| (*number, *key))
    }
}

impl FromIterator<(u32, Key)> for Keys {
    fn from_iter<T: IntoIterator<Item = (u32, Key)>>(all: T) -> Self {
        Self(all.into_iter().collect())
    }
}

/// How far a log is applied, as it is kept beside the files.
#[derive(Serialize, Deserialize)]
pub struct Read {
    log: String,
    #[serde(flatten)]
    pub at: At,
}

impl Read {
    pub fn text(&self) -> String {
        serde_json::to_string(self).expect("plain data")
    }

    /// How far `log` was read, in the words that were kept. Another log may have taken the
    /// place of the one that was read here.
    pub fn of(log: &str, kept: Option<&str>) -> At {
        let read = kept.and_then(|text| serde_json::from_str::<Self>(text).ok());
        let read = read.filter(|read| read.log == log);
        read.map(|read| read.at).unwrap_or_default()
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
    /// The file that is there while much is taken in at once. None where there never is.
    fn sign(&self) -> Option<PathBuf>;
}

/// The sign of files that a log is applied to, in their folder so that it goes along.
pub fn sign_in(files: &FileStore) -> PathBuf {
    files.root().join(".log/loading")
}

/// The sign of files that began with nothing and have not seen the end of their log yet.
/// They are no answer, also while the host is away.
pub fn is_coming(files: &FileStore) -> bool {
    coming(&sign_in(files)).exists()
}

fn coming(sign: &Path) -> PathBuf {
    sign.with_file_name("coming")
}

/// Makes what is to be added, for the place that is next. None adds nothing.
pub type Wants<'w, C> = dyn FnMut(&At) -> Result<Option<Wanted<C>>> + 'w;

pub struct Follow<'a, F> {
    pub kind: Kind,
    pub account: &'a str,
    pub log: &'a str,
    pub keys: Keys,
    /// That of the person's keys from which the newest of these comes.
    pub generation: u32,
    pub host: &'a dyn Keeper,
    /// The file that one process at a time holds to go on with this log.
    pub held: PathBuf,
    pub files: F,
}

/// What a writer wants to add at the place that is next. What it follows is filled in.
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

    pub fn hold(&self) -> Result<File> {
        Ok(lock::acquire(&self.held).map_err(StoreError::from)?)
    }

    fn at(&self) -> Result<At> {
        Ok(Read::of(self.log, self.files.read()?.as_deref()))
    }

    fn apply(&self, at: &mut At, given: &Given) -> Result<F::Made> {
        let mut next = at.clone();
        let said = self
            .log()
            .next(&mut next, given, |number| self.keys.get(number))?;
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
        while Self::visit(self.news(at)?, at, visit)?.is_some() {}
        Ok(())
    }

    fn news(&self, at: &At) -> Result<News> {
        let news = self.host.news(self.log, at.number)?;
        if news.last < at.number {
            return Err(Stop::Back.into());
        }
        if news.entries.is_empty() && news.last > at.number {
            return Err(Stop::Wrong.into());
        }
        Ok(news)
    }

    /// The same for what one answer of the host has. If there is more, the number of the
    /// last entry.
    fn visit(
        news: News,
        at: &mut At,
        visit: &mut dyn FnMut(&mut At, &Given) -> Result<bool>,
    ) -> Result<Option<u64>> {
        for given in &news.entries {
            if !visit(at, given)? {
                return Ok(None);
            }
        }
        Ok((news.last > at.number).then_some(news.last))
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

    /// The log held, with all in it applied. Others can go on with it between two answers
    /// of the host, so a long one keeps nobody waiting. `end` is until when this may take.
    pub fn current(&self, end: Option<Instant>) -> Result<File> {
        loop {
            let held = lock::acquire_until(&self.held, end).map_err(StoreError::from)?;
            let held = held.ok_or(Error::Coming(None))?;
            let sign = self.files.sign();
            if sign.as_ref().is_some_and(|sign| sign.exists()) {
                return Err(Error::Torn);
            }
            let mut at = self.at()?;
            let Some(last) = self.take_in(&mut at, sign.as_deref())? else {
                return Ok(held);
            };
            drop(held);
            if end.is_some_and(|end| Instant::now() >= end) {
                return Err(Error::Coming(Some(at.number * 100 / last)));
            }
            std::thread::sleep(lock::TURN);
        }
    }

    /// Apply what one answer of the host has.
    fn take_in(&self, at: &mut At, sign: Option<&Path>) -> Result<Option<u64>> {
        let news = self.news(at)?;
        let mut apply = |at: &mut At, given: &Given| self.apply(at, given).map(|_| true);
        let Some(sign) = sign else {
            return Self::visit(news, at, &mut apply);
        };
        let io = |error| Error::from(StoreError::Io(error));
        let coming = coming(sign);
        if at.number == 0 && news.last > 0 {
            put_sign(&coming).map_err(io)?;
        }
        let more = if news.last - at.number > MANY {
            put_sign(sign).map_err(io)?;
            let done = together(|| Self::visit(news, at, &mut apply)).map_err(io)?;
            // Half a write may be there when the disk was full. The sign stays for that.
            if !matches!(
                done,
                Err(Error::Store(StoreError::Io(_)) | Error::Turns(TurnError::Io(_)))
            ) {
                remove_file(sign).map_err(io)?;
            }
            done?
        } else {
            Self::visit(news, at, &mut apply)?
        };
        if more.is_none() {
            remove_file(&coming).map_err(io)?;
        }
        Ok(more)
    }

    /// What other computers added since is here afterwards.
    pub fn refresh(&self, end: Option<Instant>) -> Result<()> {
        self.current(end).map(drop)
    }

    /// Add what `wanted` makes of the place that is next, and apply it. None adds nothing.
    /// It is asked again when another computer was first.
    pub fn add(&self, held: &File, wanted: &mut Wants<'_, F::Change>) -> Result<Option<F::Made>> {
        let id = uuid::Uuid::new_v4().to_string();
        let (log, mut at, mut lost) = (self.log(), self.at()?, 0);
        loop {
            let Some(Wanted { mut said, instead }) = wanted(&at)? else {
                return Ok(None);
            };
            said.before.clone_from(&at.hash);
            let newest = self.keys.newest().filter(|(number, _)| *number >= at.key);
            let (key_number, key) = newest.ok_or(Stop::Key(at.key.max(1)))?;
            let number = at.number + 1;
            let new = New {
                id: id.clone(),
                body: close(&key, key_number, &log.place(&id, number), &said.text()),
            };
            if new.body.len() > BODY {
                let why = MemoryError::configuration(say("large"));
                return Err(StoreError::from(why).into());
            }
            let adding = Adding {
                after: at.number,
                generation: self.generation,
                entries: std::slice::from_ref(&new),
                instead: &instead,
                reminders: said.change.heard(),
            };
            let is_moved = match self.host.add(self.log, &adding) {
                Ok(Added::At(first)) if first == number => {
                    let given = Given {
                        number,
                        hash: hash(&new.body),
                        id: new.id,
                        body: new.body,
                    };
                    return self.apply(&mut at, &given).map(Some);
                }
                Ok(Added::At(_)) => return Err(Stop::Wrong.into()),
                Ok(Added::Moved) => true,
                // It may be there or not. What is new says it.
                Err(Fail::Unreachable) if lost < AGAIN => {
                    lost += 1;
                    false
                }
                Err(fail) => return Err(fail.into()),
            };
            let (now, made) = self.catch_up(held, &id)?;
            if made.is_some() {
                return Ok(made);
            }
            // It said that there is more, and there is not.
            if is_moved && now.number == at.number {
                return Err(Stop::Wrong.into());
            }
            at = now;
        }
    }
}
