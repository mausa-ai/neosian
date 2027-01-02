//! Verbatim restore into empty units. A scope's redo plan recovers its journals,
//! documents and reset event together. Conversation restoration retains its
//! separate journal-first contract. Occupied targets refuse before writing.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Seek, Write};
use std::path::Path;

use super::FileStore;
use super::envelope::{Envelope, render};
use super::error::{Error, MemoryError};
use super::fileio::{atomic_write, atomic_write_with, needs_separator, private_mkdir};
use super::grammar::validate_document_path;
use super::journal::{self, Act, Row};
use super::layout::{self, DOCUMENTS, VERSIONS};
use super::transaction::WriteOp;
use crate::changes::model::Change;
use crate::conversation::ids::parse_conversation_id;
use crate::conversation::rows::{
    CONVERSATIONS, PROJECTIONS, REDACTIONS as TRAIL, TURNS, render_projection, render_redaction,
    render_turn,
};
use crate::conversation::{self, Projection, Redaction, Refused, Turn};

/// A live document as an archive carries it.
pub struct Restored {
    pub path: String,
    pub content: String,
    pub envelope: Envelope,
}

/// Does a scope directory hold any document, any history or a trail?
fn scope_occupied(scope_dir: &Path) -> std::io::Result<bool> {
    Ok(
        !layout::logical_paths(&scope_dir.join(DOCUMENTS), ".md")?.is_empty()
            || !layout::logical_paths(&scope_dir.join(VERSIONS), ".jsonl")?.is_empty()
            || scope_dir.join(layout::REDACTIONS).is_file(),
    )
}

fn conversation_occupied(directory: &Path) -> bool {
    directory.join(TURNS).is_file() || directory.join(PROJECTIONS).is_file()
}

// Conversation listing shares the memory-store error surface with scope listing.
fn listing_error(error: conversation::Error) -> Error {
    match error {
        conversation::Error::Io(e) => e.into(),
        conversation::Error::Memory(e) => e.into(),
        conversation::Error::Conversation(e) => MemoryError {
            code: e.code,
            message: e.message,
            details: e.details,
        }
        .into(),
        conversation::Error::Value(message) => MemoryError {
            code: "value_error",
            message,
            details: serde_json::json!({}),
        }
        .into(),
    }
}

impl FileStore {
    /// Every conversation holding turns or projections, sorted; a foreign
    /// name is skipped, never ours to read.
    pub fn conversations(&self) -> Result<Vec<String>, Error> {
        let _held = self.lock()?;
        let parent = self.root.join(CONVERSATIONS);
        if !super::fileio::within(&self.root, &parent)? {
            return Err(
                MemoryError::path_invalid("conversations", "escapes the store root").into(),
            );
        }
        if !parent.is_dir() {
            return Ok(Vec::new());
        }
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&parent)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if entry.file_type()?.is_dir() && parse_conversation_id(&name).is_ok() {
                self.settle(&name).map_err(listing_error)?;
                if conversation_occupied(&entry.path()) {
                    found.push(name);
                }
            }
        }
        found.sort();
        Ok(found)
    }

    /// One scope, whole and verbatim: the rows' own numbers, stamps and
    /// actors, the target empty. With `beside` it may hold other documents,
    /// so that a large scope comes in parts.
    pub fn restore_scope(
        &self,
        scope: &str,
        documents: &[Restored],
        versions: Vec<Row>,
        redactions: &[Act],
        beside: bool,
    ) -> Result<(), Error> {
        let _held = self.lock()?;
        self.scope(scope)?;
        let mut occupied = false;
        for path in documents
            .iter()
            .map(|document| document.path.as_str())
            .chain(versions.iter().map(|row| row.path.as_str()))
        {
            validate_document_path(path)?;
            occupied |= layout::doc_file(&self.root, scope, path)?.exists()
                || layout::journal_file(&self.root, scope, path)?.exists();
        }
        let trail = layout::trail_file(&self.root, scope)?;
        let scope_dir = layout::scope_dir(&self.root, scope);
        if occupied || !beside && scope_occupied(&scope_dir)? {
            return Err(MemoryError::conflict(scope, None, "target_occupied").into());
        }
        let mut by_path: BTreeMap<String, Vec<Row>> = BTreeMap::new();
        for row in versions {
            by_path.entry(row.path.clone()).or_default().push(row);
        }
        let mut writes = vec![];
        for (path, mut rows) in by_path {
            rows.sort_by_key(|row| row.version);
            writes.push(WriteOp::put(
                &self.root,
                &layout::journal_file(&self.root, scope, &path)?,
                rows.iter().map(journal::render_row).collect(),
            )?);
        }
        if !redactions.is_empty() {
            let before = journal::read_acts(&trail, scope)?;
            let all = before.iter().chain(redactions);
            let all = all.map(journal::render_act).collect();
            writes.push(WriteOp::put(&self.root, &trail, all)?);
        }
        for document in documents {
            let file = layout::doc_file(&self.root, scope, &document.path)?;
            writes.push(WriteOp::put(
                &self.root,
                &file,
                render(&document.envelope, &document.content),
            )?);
        }
        if !writes.is_empty() {
            self.commit_changes(scope, writes, Change::reset("restored"))?;
        }
        Ok(())
    }

    /// One conversation, whole and verbatim, the target empty.
    pub fn restore_conversation(
        &self,
        conversation_id: &str,
        turns: &[Turn],
        projections: &[Projection],
        redactions: &[Redaction],
    ) -> Result<(), conversation::Error> {
        let _held = self.lock()?;
        let directory = self.conversation_dir(conversation_id)?;
        for name in [TURNS, PROJECTIONS, TRAIL] {
            self.conversation_file(conversation_id, name)?;
        }
        self.settle(conversation_id)?;
        if conversation_occupied(&directory) {
            return Err(Refused::conflict(conversation_id, "target_occupied").into());
        }
        if !turns.is_empty() || !projections.is_empty() {
            private_mkdir(&directory)?;
        }
        if !turns.is_empty() {
            let text: String = turns.iter().map(render_turn).collect();
            atomic_write(&directory.join(TURNS), &text, true)?;
        }
        if !projections.is_empty() {
            let text: String = projections.iter().map(render_projection).collect();
            atomic_write(&directory.join(PROJECTIONS), &text, true)?;
        }
        if !redactions.is_empty() {
            let trail = directory.join(TRAIL);
            atomic_write_with(&trail, true, |out| {
                match File::open(&trail) {
                    Ok(mut old) => {
                        let len = old.metadata()?.len();
                        let separate = needs_separator(&mut old, len)?;
                        old.rewind()?;
                        io::copy(&mut old, out)?;
                        if separate {
                            out.write_all(b"\n")?;
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e.into()),
                }
                for act in redactions {
                    out.write_all(render_redaction(act).as_bytes())?;
                }
                if turns.is_empty() && projections.is_empty() {
                    self.prepare_after_legacy_trail(conversation_id, out)?;
                }
                Ok::<_, conversation::Error>(())
            })?;
        }
        Ok(())
    }
}
