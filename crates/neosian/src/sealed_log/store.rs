//! Memory and history of an account with full encryption, behind the doors that every
//! store has (DESIGN §40.60). Reading asks the host what is new and then reads files.
//! Without the host the files answer, as they were when it last did. Most commands live
//! only a moment, so nothing is kept in memory from one call to the next.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::chain::Stop;
use super::entry::{Kind, index_key};
use super::follow::{Error, Follow, Keys, Result};
use super::history::{History, Turns};
use super::index::{Book, Index, Project};
use super::keeper::Keeper;
use super::memory::{Documents, Memory};
use super::said::MemoryChange;
use super::words::{fill, say};
use crate::chat::host::Fail;
use crate::chat::keys::Keyring;
use crate::conversation::Error as TurnError;
use crate::conversation::turn_records::{Write, Written};
use crate::store::FileStore;
use crate::store::error::{Error as StoreError, MemoryError};
use crate::store::fileio::private_mkdir;
use crate::store::grammar::Actor;
use crate::store::lock::acquire_until;

mod files;

use files::{is_marked, mark};

/// How long an agent waits for a history that this computer does not have yet.
const PATIENCE: Duration = Duration::from_secs(3);
/// Projects and keys change seldom.
const A_WHILE: Duration = Duration::from_secs(300);

/// The code of the refusal to answer from a part of a history.
pub const COMING: &str = "history_coming";

/// The host as it is for one person: it keeps their logs, and hands over their own keys.
pub trait Person: Keeper + Send + Sync {
    /// The keys of the index by the generations of the person's keys.
    fn index_keys(&self) -> crate::chat::host::Result<Keys>;
    /// Have a process of its own fetch what is missing here.
    fn go_on(&self);
}

pub fn index_keys(keyring: &Keyring) -> Keys {
    let all = keyring.generations();
    all.filter_map(|(generation, seed)| Some((u32::try_from(generation).ok()?, index_key(seed))))
        .collect()
}

pub struct SealedStore {
    /// The folder of this account.
    home: PathBuf,
    account: String,
    /// The account and this computer, as the host names who wrote.
    client: String,
    host: Box<dyn Person>,
}

/// The files of one log.
struct Opened {
    id: String,
    keys: Keys,
    generation: u32,
    files: FileStore,
}

fn refused(key: &str) -> StoreError {
    MemoryError::configuration(say(key)).into()
}

impl From<Error> for StoreError {
    fn from(error: Error) -> Self {
        match error {
            Error::Store(error) => error,
            Error::Turns(TurnError::Io(error)) => Self::Io(error),
            Error::Turns(TurnError::Memory(error)) => Self::Memory(error),
            Error::Turns(error) => Self::Value(error.text()),
            Error::Host(fail) if is_away(&fail) => {
                let why = match fail.code() {
                    // The person's browser has the account for itself, for a few minutes.
                    "account_moving" => fail.text(),
                    _ => say("unreachable"),
                };
                Self::Io(std::io::Error::new(std::io::ErrorKind::NotConnected, why))
            }
            Error::Host(fail) => match fail.code() {
                "logs_full" => refused("full"),
                "log_request_too_large" => refused("large"),
                _ => MemoryError::configuration(fail.text()).into(),
            },
            Error::Coming(here) => {
                let here = here.map(|here| fill("coming_here", &[("here", &here.to_string())]));
                let here = here.unwrap_or_default();
                MemoryError {
                    code: COMING,
                    message: fill("coming", &[("here", &here)]),
                    details: serde_json::json!({}),
                }
                .into()
            }
            // It is mended once before; this says it twice in a row.
            Error::Torn | Error::Stopped(Stop::Wrong) => refused("wrong"),
            Error::Stopped(Stop::Newer) => refused("newer"),
            Error::Stopped(Stop::Key(_)) => refused("key"),
            Error::Stopped(Stop::Back) => refused("back"),
        }
    }
}

impl From<Error> for TurnError {
    fn from(error: Error) -> Self {
        match error {
            Error::Turns(error) => error,
            other => StoreError::from(other).into(),
        }
    }
}

/// The host does not answer now, so for reading the files do in its place.
pub fn is_away(fail: &Fail) -> bool {
    match fail {
        Fail::Unreachable => true,
        Fail::Refused { status, .. } => *status == 429 || *status >= 500,
        Fail::Said(_) => false,
    }
}

impl SealedStore {
    pub fn new(home: PathBuf, account: &str, computer: &str, host: Box<dyn Person>) -> Self {
        Self {
            home,
            account: account.into(),
            client: format!("p:{account}/c:{computer}"),
            host,
        }
    }

    pub fn writer(&self) -> &str {
        &self.client
    }

    /// What some other store does and this one does not.
    pub fn absent() -> StoreError {
        refused("not_here")
    }

    fn by(&self, actor: &Actor) -> Actor {
        Actor::stamped(&crate::serve::stamp(&self.client, Some(actor.as_str())))
    }

    fn follow<'a, F>(&'a self, opened: &'a Opened, kind: Kind, files: F) -> Follow<'a, F> {
        Follow {
            kind,
            account: &self.account,
            log: &opened.id,
            keys: opened.keys.clone(),
            generation: opened.generation,
            host: self.host.as_ref(),
            held: self.beside(&opened.id, "lock"),
            files,
        }
    }

    fn memory<'a>(&'a self, opened: &'a Opened, scope: &'a str) -> Memory<'a> {
        let files = &opened.files;
        self.follow(opened, Kind::Memory, Documents { scope, files })
    }

    fn history<'a>(&'a self, opened: &'a Opened) -> History<'a> {
        let read = self.home.join(&opened.id).join(".log/read");
        let files = &opened.files;
        self.follow(opened, Kind::History, Turns { files, read })
    }

    fn with_index<T>(&self, work: impl FnOnce(&Index<'_>) -> Result<T>) -> Result<T> {
        private_mkdir(&self.home).map_err(StoreError::Io)?;
        let keys = self.host.index_keys()?;
        work(&Index::open(
            &self.home,
            &self.account,
            keys,
            self.host.as_ref(),
        )?)
    }

    pub fn index(&self) -> Result<Book> {
        self.with_index(|index| index.refresh(&self.client))
    }

    /// Its name and its repository are in the index, and nowhere at the host.
    pub fn introduce(&self, scope: &str, name: &str, repository: Option<&str>) -> Result<()> {
        self.with_index(|index| index.introduce(scope, name, repository, true, &self.client))?;
        Ok(())
    }

    fn index_mark(&self) -> PathBuf {
        self.home.join("index.asked")
    }

    fn project(&self, scope: &str) -> Result<(Project, Book)> {
        let kept = Book::open(&self.home)?;
        let known = kept.projects.get(scope).cloned();
        if let Some(project) = &known
            && is_marked(&self.index_mark(), A_WHILE)
        {
            return Ok((project.clone(), kept));
        }
        let asked = self.with_index(|index| {
            // Only a project has sessions.
            let has_history = scope.starts_with("workspace:");
            let project = index.project(scope, "", has_history, &self.client)?;
            Ok((project, index.book()?))
        });
        match (asked, known) {
            (Err(Error::Host(fail)), Some(project)) if is_away(&fail) => Ok((project, kept)),
            (asked, _) => {
                let (project, book) = asked?;
                self.clear()?;
                mark(&self.index_mark())?;
                Ok((project, book))
            }
        }
    }

    fn opened(&self, scope: &str, kind: Kind) -> Result<Opened> {
        let (project, book) = self.project(scope)?;
        let id = match kind {
            Kind::History => project.history.ok_or_else(|| refused("no_history"))?,
            _ => project.memory,
        };
        let files = FileStore::open(&self.home.join(&id)).map_err(StoreError::Io)?;
        if kind == Kind::History && !files.records_enabled()? {
            files.enable_records()?;
        }
        Ok(Opened {
            keys: book.keys(&id),
            generation: book.generation(&id),
            id,
            files,
        })
    }

    /// Have everything here: first what agents remember, which is little, then what was said.
    pub fn fetch(&self) -> Result<()> {
        private_mkdir(&self.home).map_err(StoreError::Io)?;
        let only = acquire_until(&self.home.join("fetch.lock"), Some(Instant::now()));
        let Some(_only) = only.map_err(StoreError::Io)? else {
            return Ok(());
        };
        let book = self.with_index(|index| index.refresh(&self.client))?;
        for scope in book.projects.keys() {
            self.documents(scope, |_| Ok(()))?;
        }
        let said = book
            .projects
            .iter()
            .filter(|(_, one)| one.history.is_some());
        for (scope, _) in said {
            self.up_to(scope, None, |_| Ok(()))?;
        }
        Ok(())
    }

    /// Read documents.
    pub fn documents<T>(
        &self,
        scope: &str,
        mut read: impl FnMut(&FileStore) -> std::result::Result<T, StoreError>,
    ) -> Result<T> {
        self.with(scope, Kind::Memory, |opened| {
            let is_known = opened.files.read_of_log(scope)?.is_some();
            self.look(opened, is_known, || {
                self.memory(opened, scope).refresh(None)
            })?;
            Ok(read(&opened.files)?)
        })
    }

    /// Change a document. The answer is the version it has then.
    pub fn change(
        &self,
        scope: &str,
        change: &MemoryChange,
        by: &Actor,
        expected: Option<u64>,
    ) -> Result<u64> {
        let by = self.by(by);
        self.with(scope, Kind::Memory, |opened| {
            let memory = self.memory(opened, scope);
            memory.change(change.clone(), &by, expected)
        })
    }

    pub fn erase(&self, scope: &str, path: &str, by: &Actor) -> Result<u64> {
        let by = self.by(by);
        self.with(scope, Kind::Memory, |opened| {
            self.memory(opened, scope).erase(path, &by)
        })
    }

    /// Take away every document of a project, with all versions. The answer is how many
    /// there were.
    pub fn erase_all(&self, scope: &str) -> Result<usize> {
        let there = self.documents(scope, |files| files.list_documents(scope, ""))?;
        self.with_index(|index| index.begin_anew(scope, Kind::Memory, &self.client))?;
        self.clear()?;
        Ok(there.len())
    }

    /// The scopes that have documents here.
    pub fn every_scope(&self) -> Result<Vec<String>> {
        let book = self.with_index(|index| index.refresh(&self.client))?;
        Ok(book.projects.into_keys().collect())
    }

    /// Read the conversations of one project. Where this computer does not have all of them
    /// yet and they take long, that is what it says, and they come meanwhile.
    pub fn conversations<T>(
        &self,
        scope: &str,
        read: impl FnMut(&FileStore) -> std::result::Result<T, TurnError>,
    ) -> Result<T> {
        let answer = self.up_to(scope, Some(Instant::now() + PATIENCE), read);
        if matches!(answer, Err(Error::Coming(_))) {
            self.host.go_on();
        }
        answer
    }

    fn up_to<T>(
        &self,
        scope: &str,
        end: Option<Instant>,
        mut read: impl FnMut(&FileStore) -> std::result::Result<T, TurnError>,
    ) -> Result<T> {
        self.with(scope, Kind::History, |opened| {
            let history = self.history(opened);
            let is_known = history.files.read.exists();
            self.look(opened, is_known, || history.refresh(end))?;
            Ok(read(&opened.files)?)
        })
    }

    pub fn write_part(&self, id: &str, write: &Write) -> Result<Written> {
        let mut write = write.clone();
        let named = write.actor.as_deref();
        write.actor = named.map(|named| crate::serve::stamp(&self.client, Some(named)));
        write.stamp = Some(self.client.clone());
        self.with(&scope_of(id)?, Kind::History, |opened| {
            self.history(opened).write(id, write.clone())
        })
    }

    pub fn erase_turns(
        &self,
        id: &str,
        through: Option<i64>,
        turns: Option<&[i64]>,
        by: Option<&str>,
    ) -> Result<usize> {
        let by = crate::serve::stamp(&self.client, by);
        self.with(&scope_of(id)?, Kind::History, |opened| {
            self.history(opened).erase(id, through, turns, Some(&by))
        })
    }
}

/// The project that a conversation belongs to: its id begins with `w-` and the project's.
pub fn scope_of(id: &str) -> Result<String> {
    let project = id.strip_prefix("w-").and_then(|rest| rest.get(..32));
    let project = project.and_then(|hex| uuid::Uuid::try_parse(hex).ok());
    let project = project.ok_or_else(|| refused("no_project"))?;
    Ok(format!("workspace:{project}"))
}

/// The one project of several conversations. None if there are none.
pub fn scope_of_all(ids: &[String]) -> Result<Option<String>> {
    let mut scopes = ids.iter().map(|id| scope_of(id));
    let Some(first) = scopes.next().transpose()? else {
        return Ok(None);
    };
    for scope in scopes {
        if scope? != first {
            return Err(refused("not_here").into());
        }
    }
    Ok(Some(first))
}
