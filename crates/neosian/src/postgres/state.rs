//! Postgres implements the product doors over the SQL-backed primitives.

use super::PostgresStore;
use crate::conversation::message::Message;
use crate::conversation::{self, Projection, Redaction, Turn};
use crate::state::*;
use crate::store::error::Error;
use crate::store::grammar::Actor;
use crate::store::journal::{Act, Row};
use crate::store::time::Stamp;
use crate::store::{Document, Entry, Restored};

impl State for PostgresStore {
    fn supports_changes(&self) -> Result<bool, Error> {
        self.supports_changes()
    }
    fn read_changes(
        &self,
        scope: &str,
        request: &crate::changes::model::Request,
    ) -> Result<crate::changes::model::Page, Error> {
        self.read_changes(scope, request)
    }
    fn prune_changes(
        &self,
        scope: &str,
        through: &str,
        write: bool,
    ) -> Result<crate::changes::model::Pruned, Error> {
        self.prune_changes(scope, through, write)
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
        self.search_memory(scope, request)
    }
    fn supports_optimistic_concurrency(&self) -> bool {
        true
    }
    fn read(&self, scope: &str, path: &str) -> Result<Option<Document>, Error> {
        self.read(scope, path)
    }
    fn list_documents(&self, scope: &str, prefix: &str) -> Result<Vec<Entry>, Error> {
        self.list_documents(scope, prefix)
    }
    fn document_page(
        &self,
        scope: &str,
        prefix: &str,
        cursor: Option<&str>,
        limit: i64,
    ) -> Result<crate::store::Page<Entry>, Error> {
        self.list_documents_page(scope, prefix, cursor, limit)
    }
    fn versions(&self, scope: &str, path: &str, limit: usize) -> Result<Vec<Row>, Error> {
        self.versions(scope, path, limit)
    }
    fn write(
        &self,
        scope: &str,
        path: &str,
        content: &str,
        actor: &Actor,
        expected: Option<u64>,
    ) -> Result<u64, Error> {
        Ok(self
            .write_document(scope, path, content, actor, expected)?
            .envelope
            .version)
    }
    fn delete(&self, scope: &str, path: &str, actor: &Actor) -> Result<Deleted, Error> {
        self.delete(scope, path, actor)
    }
    fn rename(&self, scope: &str, src: &str, dst: &str, actor: &Actor) -> Result<u64, Error> {
        Ok(self
            .rename_document(scope, src, dst, actor)?
            .envelope
            .version)
    }
    fn read_turns(
        &self,
        id: &str,
        after: i64,
        limit: Option<i64>,
    ) -> Result<Vec<Turn>, conversation::Error> {
        self.read_turns(id, after, limit)
    }
    fn read_projections(
        &self,
        id: &str,
        after: i64,
        limit: Option<i64>,
    ) -> Result<Vec<Projection>, conversation::Error> {
        self.read_projections(id, after, limit)
    }
    fn search_turns(
        &self,
        terms: &[String],
        ids: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<Turn>, conversation::Error> {
        self.search_turns(terms, ids, limit)
    }
    fn history_ranking(&self) -> bool {
        true
    }
    fn rank_turns(
        &self,
        request: &crate::conversation::rank::Request,
    ) -> Result<Vec<crate::conversation::rank::Ranked>, conversation::Error> {
        self.rank_turns(request)
    }
    fn read_turns_each(
        &self,
        id: &str,
        after: i64,
        limit: Option<i64>,
        visit: &mut dyn FnMut(Turn) -> Result<bool, conversation::Error>,
    ) -> Result<(), conversation::Error> {
        self.read_turns_each(id, after, limit, visit)
    }
    fn search_turns_each(
        &self,
        terms: &[String],
        ids: Option<&[String]>,
        limit: usize,
        visit: &mut dyn FnMut(Turn) -> Result<bool, conversation::Error>,
    ) -> Result<(), conversation::Error> {
        self.search_each(terms, ids, limit, visit)
    }
    fn rank_turns_each(
        &self,
        request: &crate::conversation::rank::Request,
        visit: &mut crate::conversation::page::Visit,
    ) -> Result<(), conversation::Error> {
        let fresh = crate::conversation::page::Resume::Fresh;
        let each = crate::conversation::page::Mode::Each;
        self.rank_each(request, &fresh, each, visit).map(|_| ())
    }
    fn append_turn(
        &self,
        id: &str,
        messages: Vec<Message>,
        actor: Option<String>,
    ) -> Result<Turn, conversation::Error> {
        self.append_turn(id, messages, actor)
    }
    fn history(
        &self,
        scope: &str,
        since: Option<Stamp>,
        limit: Option<usize>,
    ) -> Result<Vec<Row>, Error> {
        self.history(scope, since, limit)
    }
    fn redactions(
        &self,
        scope: &str,
        since: Option<Stamp>,
        limit: Option<usize>,
    ) -> Result<Vec<Act>, Error> {
        self.redactions(scope, since, limit)
    }
    fn redact(&self, scope: &str, path: Option<&str>, actor: &Actor) -> Result<usize, Error> {
        self.redact(scope, path, actor)
    }
    fn scopes(&self) -> Result<Vec<String>, Error> {
        self.scopes()
    }
    fn conversations(&self) -> Result<Vec<String>, Error> {
        self.conversations()
    }
    fn first_turn_stamp(&self, id: &str) -> Result<Option<Stamp>, conversation::Error> {
        if self.supports_records()? {
            return self.first_mixed_turn_stamp(id);
        }
        Ok(self
            .read_turns(id, 0, Some(1))?
            .first()
            .map(|turn| turn.created_at))
    }
    fn last_turn_number(&self, id: &str) -> Result<u64, conversation::Error> {
        self.last_turn_number(id)
    }
    fn restore_scope(
        &self,
        scope: &str,
        documents: &[Restored],
        versions: Vec<Row>,
        redactions: &[Act],
        in_parts: bool,
    ) -> Result<(), Error> {
        self.restore_scope(scope, documents, versions, redactions, in_parts)
    }
    fn restore_conversation(
        &self,
        id: &str,
        turns: &[Turn],
        projections: &[Projection],
        redactions: &[Redaction],
    ) -> Result<(), conversation::Error> {
        self.restore_conversation(id, turns, projections, redactions)
    }
    fn redact_turns(
        &self,
        id: &str,
        through: Option<i64>,
        turns: Option<&[i64]>,
        actor: Option<&str>,
    ) -> Result<usize, conversation::Error> {
        self.redact_turns(id, through, turns, actor)
    }
    fn turn_redactions(
        &self,
        ids: Option<&[String]>,
        since: Option<Stamp>,
        limit: i64,
    ) -> Result<Vec<Redaction>, conversation::Error> {
        self.turn_redactions(ids, since, limit)
    }
}
