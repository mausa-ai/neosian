//! Which projects there are, and the keys of their logs (DESIGN §40.60). The index is the
//! one log whose keys come from the person's own keyring, so a new computer begins here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::chain::Stop;
use super::entry::Kind;
use super::follow::{Files, Follow, Keys, Read, Result, Wanted};
use super::keeper::Keeper;
use super::names::Names;
use super::said::{IndexChange, Said};
use crate::chat::crypto::{Key, b64, key, random};
use crate::store::error::Error as StoreError;
use crate::store::fileio::{atomic_write, private_mkdir, remove_file};
use crate::store::time::Stamp;

const FILE: &str = "index.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    pub memory: String,
    /// The person's own documents have none.
    pub history: Option<String>,
    #[serde(default)]
    pub repository: Option<String>,
}

impl Project {
    /// As the index says it.
    fn said(&self, scope: &str) -> IndexChange {
        IndexChange::Project {
            project: scope.into(),
            name: self.name.clone(),
            memory: self.memory.clone(),
            history: self.history.clone(),
            repository: self.repository.clone(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    /// The keys of the person that it came with.
    generation: u32,
    key: String,
}

/// What the index says, as it is kept on this computer. It has keys in it, so it cannot be
/// printed by accident.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Book {
    read: Option<String>,
    /// By the scope of their documents.
    pub projects: BTreeMap<String, Project>,
    keys: BTreeMap<String, Vec<Kept>>,
    #[serde(default)]
    names: Option<String>,
}

impl Book {
    /// As it was when the host last answered.
    pub fn open(home: &Path) -> Result<Self> {
        match std::fs::read_to_string(home.join(FILE)) {
            Ok(text) => Ok(serde_json::from_str(&text).unwrap_or_default()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(StoreError::Io(error).into()),
        }
    }

    /// The keys of a log, for whoever reads or writes it.
    pub fn keys(&self, log: &str) -> Keys {
        let kept = self.keys.get(log).into_iter().flatten();
        let keys = kept.filter_map(|one| key(&one.key).ok());
        (1..).zip(keys).collect()
    }

    /// The generation of the person's keys from which the newest key of a log comes.
    pub fn generation(&self, log: &str) -> u32 {
        let kept = self.keys.get(log).and_then(|all| all.last());
        kept.map_or(0, |one| one.generation)
    }

    /// The names of projects as the host may hear them. None before anybody said the key.
    pub fn names(&self) -> Option<Names> {
        let named = self.names.as_deref()?;
        key(named).ok().map(Names::new)
    }

    pub fn has(&self, log: &str) -> bool {
        self.keys.contains_key(log)
    }

    /// The logs in use whose newest key is older than the person's. Somebody who may no
    /// longer read along would have it.
    fn old(&self, generation: u32) -> Vec<String> {
        let logs = self.projects.values();
        let logs = logs.flat_map(|one| [Some(&one.memory), one.history.as_ref()]);
        let is_old = |log: &&String| {
            let kept = self.keys.get(*log).and_then(|all| all.last());
            kept.is_some_and(|one| one.generation < generation)
        };
        logs.flatten().filter(is_old).cloned().collect()
    }

    fn apply(&mut self, change: &IndexChange, generation: u32) -> std::result::Result<(), Stop> {
        match change {
            IndexChange::Project {
                project,
                name,
                memory,
                history,
                repository,
            } => {
                // Who says nothing of it does not take it away.
                let known = self.projects.get(project);
                let known = known.and_then(|one| one.repository.clone());
                let made = Project {
                    name: name.clone(),
                    memory: memory.clone(),
                    history: history.clone(),
                    repository: repository.clone().or(known),
                };
                let old = self.projects.insert(project.clone(), made);
                self.forget(old);
            }
            IndexChange::Key { log, number, key } => {
                let kept = self.keys.entry(log.clone()).or_default();
                if *number != kept.len() as u32 + 1 || crate::chat::crypto::key(key).is_err() {
                    return Err(Stop::Wrong);
                }
                kept.push(Kept {
                    generation,
                    key: key.clone(),
                });
            }
            IndexChange::End { project } => {
                let old = self.projects.remove(project);
                self.forget(old);
            }
            IndexChange::Names { key } => {
                if crate::chat::crypto::key(key).is_err() {
                    return Err(Stop::Wrong);
                }
                self.names.get_or_insert_with(|| key.clone());
            }
        }
        Ok(())
    }

    /// The keys of logs that nothing names any more.
    fn forget(&mut self, old: Option<Project>) {
        let Some(old) = old else { return };
        for log in [Some(old.memory), old.history].into_iter().flatten() {
            let mut all = self.projects.values();
            if !all.any(|one| one.memory == log || one.history.as_ref() == Some(&log)) {
                self.keys.remove(&log);
            }
        }
    }
}

struct File<'a> {
    home: &'a Path,
}

impl Files for File<'_> {
    type Change = IndexChange;
    type Made = ();

    fn read(&self) -> Result<Option<String>> {
        Ok(Book::open(self.home)?.read)
    }

    fn apply(&self, said: &Said<IndexChange>, read: &Read) -> Result<()> {
        let mut book = Book::open(self.home)?;
        book.apply(&said.change, read.at.key)?;
        book.read = Some(read.text());
        let text = serde_json::to_string(&book).expect("plain data");
        private_mkdir(self.home).map_err(StoreError::Io)?;
        atomic_write(&self.home.join(FILE), &text, true).map_err(StoreError::Io)?;
        Ok(())
    }

    fn sign(&self) -> Option<PathBuf> {
        None
    }
}

pub struct Index<'a> {
    /// The folder of this account.
    home: &'a Path,
    account: &'a str,
    log: String,
    /// By the generations of the person's keys.
    keys: Keys,
    host: &'a dyn Keeper,
}

impl<'a> Index<'a> {
    /// The index of the account, made if there is none yet.
    pub fn open(
        home: &'a Path,
        account: &'a str,
        keys: Keys,
        host: &'a dyn Keeper,
    ) -> Result<Self> {
        let find = || -> Result<Option<String>> {
            let mut logs = host.logs()?.into_iter();
            Ok(logs.find(|one| one.kind == "index").map(|one| one.id))
        };
        let log = match find()? {
            Some(log) => log,
            None => {
                let id = uuid::Uuid::new_v4().to_string();
                // Another computer may have been first. Then there is that one.
                let made = host.make(&id, Kind::Index);
                match find()? {
                    Some(log) => log,
                    None => return Err(made.err().map_or(Stop::Wrong.into(), Into::into)),
                }
            }
        };
        // Another index took the place of the one that was read here: the person began anew.
        if Read::of(&log, Book::open(home)?.read.as_deref()).number == 0 {
            remove_file(&home.join(FILE)).map_err(StoreError::Io)?;
        }
        Ok(Self {
            home,
            account,
            log,
            keys,
            host,
        })
    }

    fn follow(&self) -> Follow<'_, File<'_>> {
        Follow {
            kind: Kind::Index,
            account: self.account,
            log: &self.log,
            keys: self.keys.clone(),
            generation: self.generation(),
            host: self.host,
            held: self.home.join("index.lock"),
            files: File { home: self.home },
        }
    }

    pub fn book(&self) -> Result<Book> {
        Book::open(self.home)
    }

    /// What it says now. Where a computer was removed since, the logs get new keys.
    pub fn refresh(&self, by: &str) -> Result<Book> {
        self.follow().refresh(None)?;
        for log in self.book()?.old(self.generation()) {
            self.add_key(&log, self.generation(), by)?;
        }
        if self.book()?.names.is_none() {
            let made: Key = random();
            self.say(by, &mut |book| {
                let key = b64(&made);
                book.names.is_none().then_some(IndexChange::Names { key })
            })?;
        }
        self.book()
    }

    fn say(&self, by: &str, change: &mut dyn FnMut(&Book) -> Option<IndexChange>) -> Result<()> {
        let follow = self.follow();
        let held = follow.hold()?;
        follow.add(&held, &mut |_| {
            let change = change(&self.book()?);
            Ok(change.map(|change| Wanted {
                said: Said {
                    at: Stamp::now(),
                    by: by.into(),
                    before: None,
                    erased: false,
                    change,
                },
                instead: vec![],
            }))
        })?;
        Ok(())
    }

    /// A new key for a log whose newest one is from before `generation`.
    fn add_key(&self, log: &str, generation: u32, by: &str) -> Result<()> {
        let key: Key = random();
        self.say(by, &mut |book| {
            let kept = book.keys.get(log).map(Vec::as_slice).unwrap_or_default();
            let is_old = kept.last().is_none_or(|one| one.generation < generation);
            is_old.then(|| IndexChange::Key {
                log: log.into(),
                number: kept.len() as u32 + 1,
                key: b64(&key),
            })
        })
    }

    /// An empty log with its first key. Nothing names it yet.
    fn make(&self, kind: Kind, by: &str) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        self.host.make(&id, kind)?;
        self.add_key(&id, self.generation(), by)?;
        Ok(id)
    }

    /// The newest keys of the person.
    fn generation(&self) -> u32 {
        self.keys.newest().map_or(0, |(generation, _)| generation)
    }

    /// The logs of a project, made if it has none.
    pub fn project(&self, scope: &str, name: &str, has_history: bool, by: &str) -> Result<Project> {
        self.introduce(scope, name, None, has_history, by)
    }

    /// The same, with the plain fingerprint of the repository that it was made for.
    pub fn introduce(
        &self,
        scope: &str,
        name: &str,
        repository: Option<&str>,
        has_history: bool,
        by: &str,
    ) -> Result<Project> {
        if let Some(mut found) = self.refresh(by)?.projects.remove(scope) {
            if found.name.is_empty() && !name.is_empty() {
                found.name = name.into();
                self.say(by, &mut |book| {
                    let mut now = book.projects.get(scope)?.clone();
                    let has_none = now.name.is_empty();
                    now.name = name.into();
                    has_none.then(|| now.said(scope))
                })?;
            }
            return Ok(found);
        }
        let history = has_history.then(|| self.make(Kind::History, by));
        let made = Project {
            name: name.into(),
            memory: self.make(Kind::Memory, by)?,
            history: history.transpose()?,
            repository: repository.map(str::to_owned),
        };
        self.say(by, &mut |book| {
            (!book.projects.contains_key(scope)).then(|| made.said(scope))
        })?;
        let found = self.book()?.projects.remove(scope).ok_or(Stop::Wrong)?;
        if found != made {
            // Another computer was first. These two have nothing in them.
            for log in [Some(made.memory), made.history].into_iter().flatten() {
                self.host.remove(&log)?;
            }
        }
        Ok(found)
    }

    /// Put an empty log in the place of one, and delete that one with all that is in it.
    pub fn begin_anew(&self, scope: &str, kind: Kind, by: &str) -> Result<()> {
        let Some(before) = self.refresh(by)?.projects.remove(scope) else {
            return Ok(());
        };
        let id = self.make(kind, by)?;
        let old = match kind {
            Kind::History => before.history.clone(),
            _ => Some(before.memory.clone()),
        };
        self.say(by, &mut |book| {
            let mut now = book.projects.get(scope)?.clone();
            let place = match kind {
                Kind::History => now.history.as_mut(),
                _ => Some(&mut now.memory),
            };
            let place = place.filter(|place| Some(&**place) == old.as_ref())?;
            place.clone_from(&id);
            Some(now.said(scope))
        })?;
        match old {
            Some(old) => Ok(self.host.remove(&old)?),
            None => Ok(()),
        }
    }

    /// The project is deleted, with all that is in it. People do that in the web app, so
    /// here only tests do.
    #[cfg(test)]
    pub fn end(&self, scope: &str, by: &str) -> Result<()> {
        let Some(ended) = self.refresh(by)?.projects.remove(scope) else {
            return Ok(());
        };
        self.say(by, &mut |book| {
            let is_there = book.projects.get(scope) == Some(&ended);
            is_there.then(|| IndexChange::End {
                project: scope.into(),
            })
        })?;
        for log in [Some(ended.memory), ended.history].into_iter().flatten() {
            self.host.remove(&log)?;
        }
        Ok(())
    }
}
