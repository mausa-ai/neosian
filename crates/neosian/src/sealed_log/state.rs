//! The sealed store as every door of neosian knows a store.

use super::said::MemoryChange;
use super::store::{SealedStore, scope_of, scope_of_all};
use crate::conversation::message::Message;
use crate::conversation::{self, Projection, Redaction, Turn};
use crate::state::{Deleted, State};
use crate::store::error::Error;
use crate::store::grammar::Actor;
use crate::store::journal::{Act, Row};
use crate::store::time::Stamp;
use crate::store::{Document, Entry, Restored};

/// Ask the files the same, once they have what other computers did.
macro_rules! documents {
    ($self:ident, $scope:ident, $ask:ident($($with:expr),*)) => {
        Ok($self.documents($scope, |files| State::$ask(files, $scope, $($with),*))?)
    };
}

macro_rules! turns {
    ($self:ident, $id:ident, $ask:ident($($with:expr),*)) => {{
        let scope = scope_of($id)?;
        Ok($self.conversations(&scope, |files| State::$ask(files, $id, $($with),*))?)
    }};
}

impl State for SealedStore {
    fn supports_changes(&self) -> Result<bool, Error> {
        Ok(true)
    }
    fn read_changes(
        &self,
        scope: &str,
        request: &crate::changes::model::Request,
    ) -> Result<crate::changes::model::Page, Error> {
        documents!(self, scope, read_changes(request))
    }
    fn prune_changes(
        &self,
        scope: &str,
        through: &str,
        write: bool,
    ) -> Result<crate::changes::model::Pruned, Error> {
        documents!(self, scope, prune_changes(through, write))
    }
    fn memory_ranking(&self, _scope: &str) -> bool {
        true
    }
    fn memory_passages(&self, _scope: &str) -> bool {
        true
    }
    fn search_memory(
        &self,
        scope: &str,
        request: &crate::memory::search::Request,
    ) -> Result<crate::memory::search::Page, Error> {
        documents!(self, scope, search_memory(request))
    }
    fn supports_optimistic_concurrency(&self) -> bool {
        true
    }
    fn client(&self) -> Option<&str> {
        Some(self.writer())
    }
    fn read(&self, scope: &str, path: &str) -> Result<Option<Document>, Error> {
        documents!(self, scope, read(path))
    }
    fn list_documents(&self, scope: &str, prefix: &str) -> Result<Vec<Entry>, Error> {
        documents!(self, scope, list_documents(prefix))
    }
    fn document_page(
        &self,
        scope: &str,
        prefix: &str,
        cursor: Option<&str>,
        limit: i64,
    ) -> Result<crate::store::Page<Entry>, Error> {
        documents!(self, scope, document_page(prefix, cursor, limit))
    }
    fn versions(&self, scope: &str, path: &str, limit: usize) -> Result<Vec<Row>, Error> {
        documents!(self, scope, versions(path, limit))
    }
    fn write(
        &self,
        scope: &str,
        path: &str,
        content: &str,
        actor: &Actor,
        expected: Option<u64>,
    ) -> Result<u64, Error> {
        let change = MemoryChange::Write {
            path: path.into(),
            version: 0,
            content: Some(content.into()),
        };
        Ok(self.change(scope, &change, actor, expected)?)
    }
    fn delete(&self, scope: &str, path: &str, actor: &Actor) -> Result<Deleted, Error> {
        let change = MemoryChange::Delete {
            path: path.into(),
            version: 0,
        };
        let version = match self
            .change(scope, &change, actor, None)
            .map_err(Error::from)
        {
            Ok(version) => Some(version),
            Err(Error::Memory(error)) if error.code == "memory_document_not_found" => None,
            Err(error) => return Err(error),
        };
        Ok(Deleted {
            removed: version.is_some(),
            version,
        })
    }
    fn rename(&self, scope: &str, src: &str, dst: &str, actor: &Actor) -> Result<u64, Error> {
        let change = MemoryChange::Rename {
            from: src.into(),
            to: dst.into(),
            version: 0,
            content: None,
        };
        Ok(self.change(scope, &change, actor, None)?)
    }
    fn read_turns(
        &self,
        id: &str,
        after: i64,
        limit: Option<i64>,
    ) -> Result<Vec<Turn>, conversation::Error> {
        turns!(self, id, read_turns(after, limit))
    }
    fn read_projections(
        &self,
        id: &str,
        after: i64,
        limit: Option<i64>,
    ) -> Result<Vec<Projection>, conversation::Error> {
        turns!(self, id, read_projections(after, limit))
    }
    fn search_turns(
        &self,
        terms: &[String],
        ids: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<Turn>, conversation::Error> {
        let Some(scope) = scope_of_all(ids.unwrap_or_default())? else {
            return Ok(vec![]);
        };
        Ok(self.conversations(&scope, |files| files.search_turns(terms, ids, limit))?)
    }
    fn history_ranking(&self) -> bool {
        true
    }
    fn rank_turns(
        &self,
        request: &crate::conversation::rank::Request,
    ) -> Result<Vec<crate::conversation::rank::Ranked>, conversation::Error> {
        let Some(scope) = scope_of_all(request.ids.as_deref().unwrap_or_default())? else {
            return Ok(vec![]);
        };
        Ok(self.conversations(&scope, |files| files.rank_turns(request))?)
    }
    fn append_turn(
        &self,
        _: &str,
        _: Vec<Message>,
        _: Option<String>,
    ) -> Result<Turn, conversation::Error> {
        // Everything that records here sends parts.
        Err(Self::absent().into())
    }
    fn history(
        &self,
        scope: &str,
        since: Option<Stamp>,
        limit: Option<usize>,
    ) -> Result<Vec<Row>, Error> {
        documents!(self, scope, history(since, limit))
    }
    fn redactions(
        &self,
        scope: &str,
        since: Option<Stamp>,
        limit: Option<usize>,
    ) -> Result<Vec<Act>, Error> {
        documents!(self, scope, redactions(since, limit))
    }
    fn redact(&self, scope: &str, path: Option<&str>, actor: &Actor) -> Result<usize, Error> {
        match path {
            Some(path) => Ok(self.erase(scope, path, actor)? as usize),
            None => Ok(self.erase_all(scope)?),
        }
    }
    fn scopes(&self) -> Result<Vec<String>, Error> {
        Ok(self.every_scope()?)
    }
    fn conversations(&self) -> Result<Vec<String>, Error> {
        Err(Self::absent())
    }
    fn last_turn_number(&self, id: &str) -> Result<u64, conversation::Error> {
        turns!(self, id, last_turn_number())
    }
    fn restore_scope(
        &self,
        _: &str,
        _: &[Restored],
        _: Vec<Row>,
        _: &[Act],
        _: bool,
    ) -> Result<(), Error> {
        Err(Self::absent())
    }
    fn restore_conversation(
        &self,
        _: &str,
        _: &[Turn],
        _: &[Projection],
        _: &[Redaction],
    ) -> Result<(), conversation::Error> {
        Err(Self::absent().into())
    }
    fn redact_turns(
        &self,
        id: &str,
        through: Option<i64>,
        turns: Option<&[i64]>,
        actor: Option<&str>,
    ) -> Result<usize, conversation::Error> {
        Ok(self.erase_turns(id, through, turns, actor)?)
    }
    fn turn_redactions(
        &self,
        ids: Option<&[String]>,
        since: Option<Stamp>,
        limit: i64,
    ) -> Result<Vec<Redaction>, conversation::Error> {
        let Some(scope) = scope_of_all(ids.unwrap_or_default())? else {
            return Ok(vec![]);
        };
        Ok(self.conversations(&scope, |files| files.turn_redactions(ids, since, limit))?)
    }
    fn first_turn_stamp(&self, id: &str) -> Result<Option<Stamp>, conversation::Error> {
        turns!(self, id, first_turn_stamp())
    }
}
