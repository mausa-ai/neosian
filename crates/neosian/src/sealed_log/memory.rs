//! The documents of one project, in files here and as a log on the host (DESIGN §40.60).

use std::path::PathBuf;

use super::chain::{At, Stop};
use super::entry::{close, key_number};
use super::follow::{Error, Files, Follow, Read, Result, Wanted, sign_in};
use super::keeper::INSTEAD;
use super::said::{MemoryChange, Said};
use crate::store::error::{Error as StoreError, MemoryError};
use crate::store::grammar::Actor;
use crate::store::time::Stamp;
use crate::store::{Applied, Doing, FileStore};

pub struct Documents<'a> {
    pub scope: &'a str,
    pub files: &'a FileStore,
}

pub type Memory<'a> = Follow<'a, Documents<'a>>;

impl Documents<'_> {
    /// The version that a change makes, and for an erasure how many documents it reached.
    fn change(
        &self,
        doing: Doing,
        change: &MemoryChange,
        by: &Actor,
        expected: Option<u64>,
    ) -> std::result::Result<u64, StoreError> {
        let files = self.files.doing(doing);
        match change {
            MemoryChange::Write { path, content, .. } => {
                let text = content.as_deref().unwrap_or_default();
                files.write(self.scope, path, text, by, expected)
            }
            MemoryChange::Rename { from, to, .. } => files.rename(self.scope, from, to, by),
            MemoryChange::Delete { path, .. } => files
                .delete(self.scope, path, by)?
                .ok_or_else(|| MemoryError::not_found(self.scope, path).into()),
            MemoryChange::Erase { path } => {
                let reached = files.redact(self.scope, Some(path), by)?;
                Ok(reached as u64)
            }
        }
    }
}

impl Files for Documents<'_> {
    type Change = MemoryChange;
    type Made = u64;

    fn read(&self) -> Result<Option<String>> {
        Ok(self.files.read_of_log(self.scope)?)
    }

    fn apply(&self, said: &Said<MemoryChange>, read: &Read) -> Result<u64> {
        let by = Actor::stamped(&said.by);
        // Whoever wrote it rehearsed it, with the same files. Another version or a refusal
        // says that the files here are not the same, so nothing is written.
        let rehearsed = self.change(Doing::Rehearsed(said.at), &said.change, &by, None);
        match (rehearsed, said.change.version()) {
            (Ok(_), None) => {}
            (Ok(makes), Some(version)) if makes == version => {}
            (Err(StoreError::Io(error)), _) => return Err(StoreError::Io(error).into()),
            _ => return Err(Stop::Wrong.into()),
        }
        let again = Applied {
            at: said.at,
            read: Some(read.text()),
            text: said.change.content().cloned(),
        };
        Ok(self.change(Doing::Again(again), &said.change, &by, None)?)
    }

    fn sign(&self) -> Option<PathBuf> {
        Some(sign_in(self.files))
    }
}

impl Memory<'_> {
    /// Do it on the host and here. `expected` is the version that the writer had read. The
    /// answer is the version it made; every refusal is the file store's own.
    pub fn change(
        &self,
        mut change: MemoryChange,
        by: &Actor,
        expected: Option<u64>,
    ) -> Result<u64> {
        let held = self.current(None)?;
        let made = self.add(&held, &mut |_| {
            let at = Stamp::now();
            let rehearsed = Doing::Rehearsed(at);
            let makes = self.files.change(rehearsed, &change, by, expected)?;
            change.makes(makes);
            if let MemoryChange::Rename { from, content, .. } = &mut change {
                let moved = self.files.files.read(self.files.scope, from)?;
                let moved = moved.filter(|one| !one.envelope.redacted);
                *content = moved.map(|one| one.content);
            }
            let instead = match &change {
                MemoryChange::Erase { .. } if makes == 0 => return Ok(None),
                MemoryChange::Erase { path } => self.without(path)?,
                _ => vec![],
            };
            Ok(Some(Wanted {
                said: Said {
                    at,
                    by: by.as_str().into(),
                    before: None,
                    erased: false,
                    change: change.clone(),
                },
                instead,
            }))
        })?;
        Ok(made.unwrap_or_default())
    }

    /// Take the text out of every version of a document, on the host and everywhere. The
    /// answer is how many documents there were, 0 or 1.
    pub fn erase(&self, path: &str, by: &Actor) -> Result<u64> {
        let change = || MemoryChange::Erase { path: path.into() };
        let count = self.change(change(), by, None)?;
        while !self.without(path)?.is_empty() {
            self.change(change(), by, None)?;
        }
        Ok(count)
    }

    /// The entries that have a text of this document, each as it is without it: as many as
    /// one request replaces.
    fn without(&self, path: &str) -> Result<Vec<(u64, Vec<u8>)>> {
        let mut found = vec![];
        let log = self.log();
        self.each(&mut At::default(), &mut |at, given| {
            let mut said: Said<MemoryChange> =
                log.next(at, given, |number| self.keys.get(number))?;
            if said.change.forget(path) {
                said.erased = true;
                let number = key_number(&given.body).map_err(|_| Error::from(Stop::Wrong))?;
                let key = self.keys.get(number).ok_or(Stop::Key(number))?;
                let place = log.place(&given.id, given.number);
                found.push((given.number, close(&key, number, &place, &said.text())));
            }
            Ok(found.len() < INSTEAD)
        })?;
        Ok(found)
    }
}
