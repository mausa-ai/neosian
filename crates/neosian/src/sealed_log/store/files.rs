//! The files of each log on this computer: how new they are, and what happens when they are
//! not what they should be. Everything is on the host as well, so they can be made once more.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{A_WHILE, Opened, SealedStore, is_away};
use crate::sealed_log::chain::Stop;
use crate::sealed_log::entry::Kind;
use crate::sealed_log::follow::{Error, Result, is_coming, sign_in};
use crate::sealed_log::index::Book;
use crate::store::error::Error as StoreError;
use crate::store::fileio::{atomic_write, remove_file, remove_tree};

/// What a command asks for twice in a row is not asked for twice.
const JUST_NOW: Duration = Duration::from_secs(2);

/// What `<log>.…` beside the files of a log is.
const ASIDE: &str = "aside";
const GONE: &str = "gone";

pub fn mark(file: &Path) -> Result<()> {
    Ok(atomic_write(file, "", false).map_err(StoreError::Io)?)
}

/// Whether a file was marked within this time, by any command on this computer.
pub fn is_marked(file: &Path, within: Duration) -> bool {
    let at = std::fs::metadata(file).and_then(|one| one.modified());
    let since = at.ok().and_then(|at| at.elapsed().ok());
    since.is_some_and(|since| since < within)
}

impl SealedStore {
    /// A file or folder beside the files of a log.
    pub(super) fn beside(&self, log: &str, what: &str) -> PathBuf {
        self.home.join(format!("{log}.{what}"))
    }

    /// Delete the files of logs that are no more: all in them was erased.
    pub(super) fn clear(&self) -> Result<()> {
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
            if what == GONE {
                // Another command may be deleting it right now.
                let _ = remove_tree(&path);
                continue;
            }
            if uuid::Uuid::try_parse(log).is_err() || book.has(log) {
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

    /// Rename a folder of this log, if it is there.
    fn rename(&self, from: &Path, to: &Path) -> Result<bool> {
        match std::fs::rename(from, to) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(StoreError::Io(error).into()),
        }
    }

    /// Delete a folder of this log, so that nobody ever finds a part of it. The caller
    /// holds the log.
    fn discard(&self, log: &str, folder: &Path) -> Result<()> {
        let gone = self.beside(log, GONE);
        remove_tree(&gone).map_err(StoreError::Io)?;
        if self.rename(folder, &gone)? {
            remove_tree(&gone).map_err(StoreError::Io)?;
        }
        Ok(())
    }

    /// All of the log is here, so nobody needs the files from before.
    fn is_whole(&self, opened: &Opened) -> Result<()> {
        let aside = self.beside(&opened.id, ASIDE);
        if !aside.exists() {
            return Ok(());
        }
        let _held = self.history(opened).hold()?;
        self.discard(&opened.id, &aside)
    }

    /// Work with the files of a log, and once more where a fresh look mends it.
    pub(super) fn with<T>(
        &self,
        scope: &str,
        kind: Kind,
        mut work: impl FnMut(&Opened) -> Result<T>,
    ) -> Result<T> {
        let opened = self.opened(scope, kind)?;
        match work(&opened) {
            Err(Error::Stopped(Stop::Wrong)) => return self.anew(scope, kind, &opened, work),
            Err(Error::Torn) => {
                let _held = self.history(&opened).hold()?;
                // Another command may have been here first.
                if sign_in(&opened.files).exists() {
                    self.discard(&opened.id, opened.files.root())?;
                }
            }
            Err(Error::Stopped(Stop::Key(_))) => {}
            // Another log took its place, because everything in it was erased. Or the person
            // has new keys, because a computer was removed.
            Err(Error::Host(fail))
                if ["log_not_found", "log_keys_changed"].contains(&fail.code()) => {}
            done => return done,
        }
        remove_file(&self.index_mark()).map_err(StoreError::Io)?;
        work(&self.opened(scope, kind)?)
    }

    /// The files are not what they should be, or the host is wrong. They are made once more,
    /// and the old ones come back if that does not go well either.
    fn anew<T>(
        &self,
        scope: &str,
        kind: Kind,
        opened: &Opened,
        mut work: impl FnMut(&Opened) -> Result<T>,
    ) -> Result<T> {
        let (folder, aside) = (opened.files.root(), self.beside(&opened.id, ASIDE));
        let tried = self.beside(&opened.id, "anew");
        let is_tried = is_marked(&tried, A_WHILE);
        if is_tried {
            // Another command may be at it.
            match work(opened) {
                Err(Error::Stopped(Stop::Wrong)) => {}
                done => return done,
            }
        }
        mark(&tried)?;
        let back = || -> Result<bool> {
            let _held = self.history(opened).hold()?;
            if !aside.exists() {
                return Ok(false);
            }
            self.discard(&opened.id, folder)?;
            self.rename(&aside, folder)
        };
        // A long log comes in several commands. This was still the second time.
        if back()? || is_tried {
            return Err(Stop::Wrong.into());
        }
        {
            let _held = self.history(opened).hold()?;
            self.rename(folder, &aside)?;
        }
        let again = self.opened(scope, kind).and_then(|opened| work(&opened));
        match &again {
            // The rest comes. Until then the files from before stay aside.
            Err(Error::Coming(_)) => {}
            Err(_) => drop(back()?),
            Ok(_) => self.is_whole(opened)?,
        }
        again
    }

    /// Have what other computers did, if the host answers.
    pub(super) fn look(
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
            Err(Error::Host(fail)) if is_known && is_away(&fail) => {
                if is_coming(&opened.files) {
                    return Err(Error::Coming(None));
                }
            }
            answer => {
                answer?;
                self.is_whole(opened)?;
            }
        }
        mark(&asked)
    }
}
