//! `FileStore`: the file substrate (`memory/file.py`, DESIGN §8, §39.3),
//! written a second time so the binary reads and writes the home the
//! Python side does. One directory per scope segment:
//!
//! ```text
//! root/user%3A123/proj%3Aerp/
//!     documents/notes/api.md      envelope frontmatter + verbatim body
//!     versions/notes/api.jsonl    one row per mutation, full content
//!     redactions.jsonl            {ts, actor, path|null, count} per redact
//! ```
//!
//! Every public call holds the root-wide advisory lock for its whole
//! length, reads included, so the hooks, MCP servers and shells of both
//! implementations may share one root. The ledger reads, the pages, the
//! eraser and the restore (R2, the wire's substrate) sit in their modules.

mod changes;
pub mod cursor;
pub mod envelope;
pub(crate) mod erasure;
pub mod error;
mod exchange;
mod exchange_data;
mod exchange_files;
pub(crate) mod fileio;
pub mod grammar;
mod history;
pub mod journal;
pub mod layout;
mod ledger;
pub(crate) mod lock;
mod native_memory;
pub(crate) mod pages;
mod records;
mod restore;
pub(crate) mod scalar;
mod search;
pub mod time;
mod transaction;
mod turns;
mod write;

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use self::envelope::Envelope;
use self::error::{Error, MemoryError};
use self::grammar::{parse_scope, validate_document_path};
use self::journal::Row;
use self::layout::{DOCUMENTS, REDACTIONS, VERSIONS};
pub use self::pages::Page;
pub(crate) use self::records::TransferItem;
pub use self::restore::Restored;
pub(crate) use self::restore::reaches;
use self::time::Stamp;

/// `neosian_format`: the storage format this build reads; anything newer
/// is refused (C6).
pub const FORMAT: u64 = 1;

/// The current state of one document.
pub struct Document {
    pub envelope: Envelope,
    pub content: String,
}

/// One row of a scope listing (`MemoryEntry`): a deleted document never
/// appears, a redacted one appears flagged.
pub struct Entry {
    pub path: String,
    pub version: u64,
    pub created_at: Stamp,
    pub updated_at: Stamp,
    pub redacted: bool,
}

pub struct FileStore {
    root: PathBuf,
    doing: Doing,
}

/// How a store does what it is told. Everything but `Now` is for a log (DESIGN §40.60).
#[derive(Clone)]
pub enum Doing {
    Now,
    /// Every check and the answer as at this time, and nothing of it is kept.
    Rehearsed(Stamp),
    /// What another computer did before, as an entry says.
    Again(Applied),
}

#[derive(Clone)]
pub struct Applied {
    /// When its writer did it. Every time that is written is this one.
    pub at: Stamp,
    /// For a document: how far the log is read then, kept in one piece with the change.
    pub read: Option<String>,
    /// The text that a write or a rename left there. None if it was erased since.
    pub text: Option<String>,
}

impl FileStore {
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The store at `root`, created private when absent.
    pub fn open(root: &Path) -> io::Result<Self> {
        let root = std::path::absolute(root)?;
        fileio::private_mkdir(&root)?;
        Ok(Self {
            root: root.canonicalize()?,
            doing: Doing::Now,
        })
    }

    /// The same store, doing what follows in this way.
    pub fn doing(&self, doing: Doing) -> Self {
        Self {
            root: self.root.clone(),
            doing,
        }
    }

    fn applied(&self) -> Option<&Applied> {
        match &self.doing {
            Doing::Again(applied) => Some(applied),
            _ => None,
        }
    }

    /// The time of what is written.
    fn now(&self) -> Stamp {
        match &self.doing {
            Doing::Now => Stamp::now(),
            Doing::Rehearsed(at) | Doing::Again(Applied { at, .. }) => *at,
        }
    }

    /// None for a path never written or since deleted; a redacted
    /// document reads back with empty content.
    pub fn read(&self, scope: &str, path: &str) -> Result<Option<Document>, Error> {
        let _held = self.lock()?;
        self.scope(scope)?;
        validate_document_path(path)?;
        self.present(scope, path, &layout::doc_file(&self.root, scope, path)?)
    }

    /// The live documents of a scope, sorted by path; `prefix` is a plain
    /// string match, never validated.
    pub fn list_documents(&self, scope: &str, prefix: &str) -> Result<Vec<Entry>, Error> {
        let _held = self.lock()?;
        self.scope(scope)?;
        self.listing(scope, prefix)
    }

    fn listing(&self, scope: &str, prefix: &str) -> Result<Vec<Entry>, Error> {
        let documents = layout::scope_dir(&self.root, scope).join(DOCUMENTS);
        let mut entries = Vec::new();
        for path in layout::logical_paths(&documents, ".md")? {
            if !path.starts_with(prefix) {
                continue;
            }
            let Document { envelope, .. } =
                self.load(scope, &path, &layout::doc_file(&self.root, scope, &path)?)?;
            entries.push(Entry {
                path,
                version: envelope.version,
                created_at: envelope.created_at,
                updated_at: envelope.updated_at,
                redacted: envelope.redacted,
            });
        }
        Ok(entries)
    }

    /// A document's version rows, newest first, the most recent `limit`.
    pub fn versions(&self, scope: &str, path: &str, limit: usize) -> Result<Vec<Row>, Error> {
        let _held = self.lock()?;
        self.scope(scope)?;
        validate_document_path(path)?;
        if limit == 0 {
            // Nothing is answered, so nothing is read (#419).
            return Ok(Vec::new());
        }
        let (_, mut rows) = self.rows(scope, path)?;
        rows.reverse();
        rows.truncate(limit);
        Ok(rows)
    }

    /// Every scope holding documents, history or redactions, sorted
    /// (`file_portable.py`): a directory whose every component carries an
    /// encoded colon and spells a scope of the grammar; a foreign one is
    /// skipped, never ours to read.
    pub fn scopes(&self) -> Result<Vec<String>, Error> {
        let _held = self.lock()?;
        let mut found = Vec::new();
        walk_scopes(&self.root, &[], &mut found)?;
        found.sort();
        Ok(found)
    }

    fn lock(&self) -> io::Result<File> {
        let held = lock::acquire(&self.root.join(".store.lock"))?;
        transaction::recover(&self.root)?;
        Ok(held)
    }

    /// A request's scope checks with nothing read: a listing asked for no
    /// rows (#419).
    pub fn check_scope(&self, scope: &str) -> Result<(), Error> {
        let _held = self.lock()?;
        self.scope(scope)
    }

    /// Validate the scope and refuse a case fold, on every access: another
    /// process may have created the conflicting spelling between calls.
    fn scope(&self, scope: &str) -> Result<(), Error> {
        parse_scope(scope)?;
        let directory = layout::scope_dir(&self.root, scope);
        for path in [
            directory.clone(),
            directory.join(DOCUMENTS),
            directory.join(VERSIONS),
        ] {
            layout::contained(&self.root, path, scope)?;
        }
        if layout::case_collision(&self.root, scope)? {
            return Err(MemoryError::conflict(scope, None, "case_collision").into());
        }
        Ok(())
    }

    /// A path's sidecar and its rows, oldest first. Every row records the
    /// spelling it was written under, so a case-folding filesystem handing
    /// back another path's history is caught here (MC-13).
    fn rows(&self, scope: &str, path: &str) -> Result<(PathBuf, Vec<Row>), Error> {
        self.rows_by(journal::read_rows, scope, path)
    }

    /// The same for a writer, who needs the newest row. Much at once goes without the rest.
    fn newest(&self, scope: &str, path: &str) -> Result<(PathBuf, Vec<Row>), Error> {
        let read = match fileio::is_together() {
            true => journal::read_newest,
            false => journal::read_rows,
        };
        self.rows_by(read, scope, path)
    }

    fn rows_by(
        &self,
        read: fn(&Path, &str, &str) -> Result<Vec<Row>, Error>,
        scope: &str,
        path: &str,
    ) -> Result<(PathBuf, Vec<Row>), Error> {
        let file = layout::journal_file(&self.root, scope, path)?;
        let rows = read(&file, scope, path)?;
        if rows.first().is_some_and(|row| row.path != path) {
            return Err(MemoryError::conflict(scope, Some(path), "case_collision").into());
        }
        Ok((file, rows))
    }

    /// The live document at `file`, None when there is none.
    fn present(&self, scope: &str, path: &str, file: &Path) -> Result<Option<Document>, Error> {
        if !file.is_file() {
            return Ok(None);
        }
        self.load(scope, path, file).map(Some)
    }

    fn load(&self, scope: &str, path: &str, file: &Path) -> Result<Document, Error> {
        let text = crate::limits::read_file(file)?;
        let (envelope, content) = envelope::parse(&text, scope, path)?;
        Ok(Document {
            envelope,
            content: content.to_string(),
        })
    }
}

fn walk_scopes(dir: &Path, parts: &[String], found: &mut Vec<String>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if !entry.file_type()?.is_dir() || !name.contains("%3A") {
            continue;
        }
        let below: Vec<String> = parts.iter().cloned().chain([name]).collect();
        let decoded: Vec<String> = below.iter().map(|part| part.replace("%3A", ":")).collect();
        let scope = decoded.join("/");
        if parse_scope(&scope).is_err() {
            continue;
        }
        if occupied(&entry.path())? {
            found.push(scope);
        }
        walk_scopes(&entry.path(), &below, found)?;
    }
    Ok(())
}

/// Does a scope directory hold any document, any history or a trail?
fn occupied(scope_dir: &Path) -> io::Result<bool> {
    fn holds(dir: &Path, suffix: &str) -> io::Result<bool> {
        if !dir.is_dir() || fs::symlink_metadata(dir)?.file_type().is_symlink() {
            return Ok(false);
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                continue;
            }
            let path = entry.path();
            let found = if kind.is_dir() {
                holds(&path, suffix)?
            } else {
                path.to_string_lossy().ends_with(suffix)
            };
            if found {
                return Ok(true);
            }
        }
        Ok(false)
    }
    Ok(holds(&scope_dir.join(DOCUMENTS), ".md")?
        || holds(&scope_dir.join(VERSIONS), ".jsonl")?
        || scope_dir.join(REDACTIONS).is_file())
}

#[cfg(test)]
mod tests;
