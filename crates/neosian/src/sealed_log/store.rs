//! Memory and history of an account with full encryption, behind the doors that every
//! store has (DESIGN §40.60). Reading asks the host what is new and then reads files.
//! Without the host the files answer, as they were when it last did. Most commands live
//! only a moment, so nothing is kept in memory from one call to the next.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::chain::Stop;
use super::entry::{Kind, index_key};
use super::follow::{Error, Follow, Keys, Result};
use super::history::{History, Turns};
use super::index::{Book, Index, Project};
use super::keeper::Keeper;
use super::memory::{Documents, Memory};
use super::said::MemoryChange;
use super::words::say;
use crate::chat::host::Fail;
use crate::chat::keys::Keyring;
use crate::conversation::Error as TurnError;
use crate::conversation::turn_records::{Write, Written};
use crate::store::FileStore;
use crate::store::error::{Error as StoreError, MemoryError};
use crate::store::fileio::{atomic_write, private_mkdir, remove_file, remove_tree};
use crate::store::grammar::Actor;

/// What a command asks for twice in a row is not asked for twice.
const JUST_NOW: Duration = Duration::from_secs(2);
/// Projects and keys change seldom.
const A_WHILE: Duration = Duration::from_secs(300);

/// The host as it is for one person: it keeps their logs, and hands over their own keys.
pub trait Person: Keeper + Send + Sync {
    /// The keys of the index by the generations of the person's keys.
    fn index_keys(&self) -> crate::chat::host::Result<Keys>;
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
                let kind = std::io::ErrorKind::NotConnected;
                Self::Io(std::io::Error::new(kind, say("unreachable")))
            }
            Error::Host(fail) => match fail.code() {
                "logs_full" => refused("full"),
                "log_request_too_large" => refused("large"),
                _ => MemoryError::configuration(fail.text()).into(),
            },
            Error::Stopped(Stop::Newer) => refused("newer"),
            Error::Stopped(Stop::Key(_)) => refused("key"),
            Error::Stopped(Stop::Wrong) => refused("wrong"),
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

fn mark(file: &Path) -> Result<()> {
    Ok(atomic_write(file, "", false).map_err(StoreError::Io)?)
}

/// Whether a file was marked within this time, by any command on this computer.
fn is_marked(file: &Path, within: Duration) -> bool {
    let at = std::fs::metadata(file).and_then(|one| one.modified());
    let since = at.ok().and_then(|at| at.elapsed().ok());
    since.is_some_and(|since| since < within)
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

    /// A file or folder beside the files of a log.
    fn beside(&self, log: &str, what: &str) -> PathBuf {
        self.home.join(format!("{log}.{what}"))
    }

    fn follow<'a, F>(&'a self, opened: &'a Opened, kind: Kind, files: F) -> Follow<'a, F> {
        Follow {
            kind,
            account: &self.account,
            log: &opened.id,
            keys: opened.keys.clone(),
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

    /// Delete the files of logs that are no more: all in them was erased.
    fn clear(&self) -> Result<()> {
        let all = std::fs::read_dir(&self.home).map_err(StoreError::Io)?;
        let all: Vec<_> = all
            .collect::<std::io::Result<_>>()
            .map_err(StoreError::Io)?;
        // Read after them, it knows whatever another command makes meanwhile.
        let book = Book::open(&self.home)?;
        for entry in all {
            let path = entry.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let (log, what) = name.split_once('.').unwrap_or((&name, ""));
            let is_left = what == "aside" && !is_marked(&self.beside(log, "anew"), A_WHILE);
            if uuid::Uuid::try_parse(log).is_err() || book.has(log) && !is_left {
                continue;
            }
            match path.is_dir() {
                true => remove_tree(&path),
                false => remove_file(&path),
            }
            .map_err(StoreError::Io)?;
        }
        Ok(())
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
            id,
            files,
        })
    }

    /// Work with the files of a log, and once more where a fresh look mends it.
    fn with<T>(
        &self,
        scope: &str,
        kind: Kind,
        mut work: impl FnMut(&Opened) -> Result<T>,
    ) -> Result<T> {
        let opened = self.opened(scope, kind)?;
        match work(&opened) {
            Err(Error::Stopped(Stop::Wrong)) => return self.anew(scope, kind, &opened, work),
            Err(Error::Stopped(Stop::Key(_))) => {}
            // Another log took its place: everything in it was erased.
            Err(Error::Host(fail)) if fail.code() == "log_not_found" => {}
            done => return done,
        }
        remove_file(&self.index_mark()).map_err(StoreError::Io)?;
        work(&self.opened(scope, kind)?)
    }

    /// The files are not what they should be, or the host is wrong. Everything is there, so
    /// they are made once more. They come back if that does not go well either.
    fn anew<T>(
        &self,
        scope: &str,
        kind: Kind,
        opened: &Opened,
        mut work: impl FnMut(&Opened) -> Result<T>,
    ) -> Result<T> {
        let (folder, aside) = (self.home.join(&opened.id), self.beside(&opened.id, "aside"));
        let tried = self.beside(&opened.id, "anew");
        if is_marked(&tried, A_WHILE) {
            return work(opened);
        }
        let moved = |from: &Path, to: &Path| -> Result<()> {
            let _held = self.history(opened).hold()?;
            remove_tree(to).map_err(StoreError::Io)?;
            Ok(std::fs::rename(from, to).map_err(StoreError::Io)?)
        };
        mark(&tried)?;
        moved(&folder, &aside)?;
        let again = self.opened(scope, kind).and_then(|opened| work(&opened));
        match &again {
            Err(_) => moved(&aside, &folder)?,
            Ok(_) => remove_tree(&aside).map_err(StoreError::Io)?,
        }
        again
    }

    /// Have what other computers did, if the host answers.
    fn look(
        &self,
        opened: &Opened,
        is_known: bool,
        refresh: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let asked = self.beside(&opened.id, "asked");
        if is_known && is_marked(&asked, JUST_NOW) {
            return Ok(());
        }
        match refresh() {
            Err(Error::Host(fail)) if is_known && is_away(&fail) => {}
            answer => answer?,
        }
        mark(&asked)
    }

    /// Read documents.
    pub fn documents<T>(
        &self,
        scope: &str,
        mut read: impl FnMut(&FileStore) -> std::result::Result<T, StoreError>,
    ) -> Result<T> {
        self.with(scope, Kind::Memory, |opened| {
            let is_known = opened.files.read_of_log(scope)?.is_some();
            self.look(opened, is_known, || self.memory(opened, scope).refresh())?;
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

    /// Read the conversations of one project.
    pub fn conversations<T>(
        &self,
        scope: &str,
        mut read: impl FnMut(&FileStore) -> std::result::Result<T, TurnError>,
    ) -> Result<T> {
        self.with(scope, Kind::History, |opened| {
            let history = self.history(opened);
            let is_known = history.files.read.exists();
            self.look(opened, is_known, || history.refresh())?;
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
