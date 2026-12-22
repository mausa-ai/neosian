//! Turn records behind the server (DESIGN §40.54 items 8 to 13): what a
//! backend answers for the routes of `routes_records`, beside the callers
//! of `backend`. Files read the records marker on every request, so a
//! store enabled while the server runs is served without a restart;
//! Postgres answers from the layout it detected once.

use crate::conversation::Error;
use crate::conversation::turn_records::sweep::SweepPage;
use crate::conversation::turn_records::{
    Indexed, ReadItem, ReadPosition, RecordAnswer, RecordRead, RecordSearch, Restore, Restored,
    Write, Written,
};
use crate::limits;
use crate::postgres::PostgresStore;
use crate::store::FileStore;
use crate::store::error::MemoryError;

pub trait Records {
    /// Whether this store keeps turns as records.
    fn supports_records(&self) -> Result<bool, Error>;
    /// The store's own refusal of a records route when it keeps none.
    fn records_absent(&self) -> MemoryError;
    fn write_records(
        &self,
        id: &str,
        write: Write,
        limits: &limits::Records,
    ) -> Result<Written, Error>;
    /// One page of a record read: its items to `visit` in turn order, each
    /// turn's header before its records; where the next page starts.
    fn read_records(
        &self,
        id: &str,
        read: &RecordRead,
        visit: &mut dyn FnMut(ReadItem) -> Result<(), Error>,
    ) -> Result<Option<ReadPosition>, Error>;
    /// Every hit of a record search, in answer order.
    fn search_records(&self, search: &RecordSearch) -> Result<RecordAnswer, Error>;
    /// Whether the store answers `partial` searches from an index of its own.
    fn supports_record_search(&self) -> Result<bool, Error>;
    /// Index about `bytes` of the text that waits for the search.
    fn index_records(&self, bytes: u64) -> Result<Indexed, Error>;
    /// One page of the stale-draft sweep: at most `limit` conversations
    /// after the cursor, removed when `write`.
    fn sweep_records(
        &self,
        limit: usize,
        cursor: Option<&str>,
        write: bool,
    ) -> Result<SweepPage, Error>;
    /// One part of a restore, a probe, a commit or a discard; every item
    /// is stored as sent.
    fn restore_records(
        &self,
        id: &str,
        restore: Restore,
        limits: &limits::Records,
    ) -> Result<Restored, Error>;
}

impl Records for FileStore {
    fn supports_records(&self) -> Result<bool, Error> {
        self.records_enabled()
    }
    fn records_absent(&self) -> MemoryError {
        Self::records_absent()
    }
    fn write_records(
        &self,
        id: &str,
        write: Write,
        limits: &limits::Records,
    ) -> Result<Written, Error> {
        self.write_records(id, write, limits)
    }
    fn read_records(
        &self,
        id: &str,
        read: &RecordRead,
        visit: &mut dyn FnMut(ReadItem) -> Result<(), Error>,
    ) -> Result<Option<ReadPosition>, Error> {
        self.read_records(id, read, visit)
    }
    fn search_records(&self, search: &RecordSearch) -> Result<RecordAnswer, Error> {
        Ok(self.search_records(search)?.into())
    }
    fn supports_record_search(&self) -> Result<bool, Error> {
        Ok(false)
    }
    fn index_records(&self, _: u64) -> Result<Indexed, Error> {
        Err(PostgresStore::search_absent().into())
    }
    fn sweep_records(
        &self,
        limit: usize,
        cursor: Option<&str>,
        write: bool,
    ) -> Result<SweepPage, Error> {
        self.sweep_records(limit, cursor, write)
    }
    fn restore_records(
        &self,
        id: &str,
        restore: Restore,
        limits: &limits::Records,
    ) -> Result<Restored, Error> {
        self.restore_records(id, restore, limits)
    }
}

impl Records for PostgresStore {
    fn supports_records(&self) -> Result<bool, Error> {
        Ok(self.supports_records()?)
    }
    fn records_absent(&self) -> MemoryError {
        Self::records_absent()
    }
    fn write_records(
        &self,
        id: &str,
        write: Write,
        limits: &limits::Records,
    ) -> Result<Written, Error> {
        self.write_records(id, write, limits)
    }
    fn read_records(
        &self,
        id: &str,
        read: &RecordRead,
        visit: &mut dyn FnMut(ReadItem) -> Result<(), Error>,
    ) -> Result<Option<ReadPosition>, Error> {
        self.read_records(id, read, visit)
    }
    fn search_records(&self, search: &RecordSearch) -> Result<RecordAnswer, Error> {
        self.answer_records(search)
    }
    fn supports_record_search(&self) -> Result<bool, Error> {
        Ok(self.supports_record_search()?)
    }
    fn index_records(&self, bytes: u64) -> Result<Indexed, Error> {
        self.index_records(bytes)
    }
    fn sweep_records(
        &self,
        limit: usize,
        cursor: Option<&str>,
        write: bool,
    ) -> Result<SweepPage, Error> {
        self.sweep_records(limit, cursor, write)
    }
    fn restore_records(
        &self,
        id: &str,
        restore: Restore,
        limits: &limits::Records,
    ) -> Result<Restored, Error> {
        self.restore_records(id, restore, limits)
    }
}
