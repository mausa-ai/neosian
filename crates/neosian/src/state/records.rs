//! The record methods of a concrete store (DESIGN §40.54 items 9 to 13),
//! beside `State` and never on it: the trait is a frozen seam, and only a
//! FileStore, a PostgresStore and a server keep records. `Source::keeper`
//! answers `None` while a store keeps no records, so a caller can tell the
//! capability's absence from a refusal. A local store is written under
//! the record limits read with its keeper and its reads are capped by
//! `NEOSIAN_MAX_PAGE_BYTES`, as `neosian serve` caps them; a server checks
//! its own limits and is asked only when its handshake declared turn
//! records version 1. A server's failure keeps its status, `Retry-After`,
//! code and details. A profile reaches these methods only through
//! `profile/routing/records.rs`, under its history authority, and never
//! reaches a restore or the sweep.

use super::State;
use crate::chat::host::Fail;
use crate::conversation::Error;
use crate::conversation::rank::Order;
use crate::conversation::turn_records::sweep::SweepPage;
use crate::conversation::turn_records::{
    Indexed, ReadItem, ReadPosition, RecordAnswer, RecordRead, RecordSearch, Restore, Restored,
    Write, Written,
};
use crate::limits;
use crate::postgres::PostgresStore;
use crate::remote::RemoteStore;
use crate::remote::records::{Answered, Failure, RecordPage, RecordQuery, Refusal};
use crate::remote::selection::Selection;
use crate::sealed_log::follow;
use crate::sealed_log::store::{SealedStore, is_away, scope_of, scope_of_all};
use crate::sealed_log::wire::OVER;
use crate::store::FileStore;
use crate::store::error::{Error as StoreError, MemoryError};

mod reader;
pub use reader::HistoryReader;

/// Hits a search answers when it names no `limit`, as the route answers.
const HITS: usize = 20;

/// A store selected directly: a FileStore, a PostgresStore or a server. Or the sealed logs
/// that an account with full encryption has in place of a server's store.
pub enum Source {
    File(FileStore),
    Postgres(Box<PostgresStore>),
    Remote(Box<RemoteStore>),
    Sealed(Box<SealedStore>),
}

/// Why a record method did not answer.
#[derive(Debug)]
pub enum Fault {
    /// A local store's refusal or failure, or this side's own refusal.
    Local(Error),
    /// A server's failure as it came.
    Remote(Failure),
}

impl From<Error> for Fault {
    fn from(error: Error) -> Self {
        Self::Local(error)
    }
}

impl From<StoreError> for Fault {
    fn from(error: StoreError) -> Self {
        Self::Local(error.into())
    }
}

/// What the host of sealed logs answers, as a server's store would have said it, so that
/// a turn waits for it in the same way.
impl From<follow::Error> for Fault {
    fn from(error: follow::Error) -> Self {
        let (status, code) = match &error {
            follow::Error::Host(fail) if fail.code() == "logs_full" => (413, "storage_exceeded"),
            // Nobody is refused: the turn goes to the host's store, with the next try.
            follow::Error::Host(fail) if fail.code() == OVER => (503, OVER),
            follow::Error::Host(Fail::Refused { status, .. })
                if matches!(status, 401 | 403 | 429) =>
            {
                (*status, "refused")
            }
            follow::Error::Host(fail) if is_away(fail) => {
                return Self::Remote(Failure::Transport(error.into()));
            }
            follow::Error::Host(_) | follow::Error::Stopped(_) => (503, "sealed_log"),
            _ => return Self::Local(error.into()),
        };
        Self::Remote(Failure::Refused(Box::new(Refusal {
            status,
            retry_after: None,
            code: Some(code.into()),
            message: match Error::from(error) {
                Error::Memory(said) => said.message,
                other => other.text(),
            },
            details: serde_json::Value::Null,
        })))
    }
}

impl Fault {
    /// The fault as a command reports it: a local error as it is, a
    /// server's failure in its own words.
    pub fn into_error(self) -> Error {
        match self {
            Self::Local(error) => error,
            Self::Remote(failure) => Error::Value(failure.to_string()),
        }
    }
}

/// The five record methods, as a store or a profile answers them. The
/// lander writes, the archive import restores, `records drafts` sweeps,
/// recall reads and the history search door searches (`HistoryReader`).
pub trait Records {
    /// One part of a draft, a probe, a seal or a discard.
    fn write(&self, id: &str, write: Write) -> Result<Written, Fault>;
    /// A conversation's turns as records, a page at a time: `visit` takes
    /// each page with its continuation and says whether to go on.
    fn read(
        &self,
        id: &str,
        read: &RecordRead,
        visit: &mut dyn FnMut(RecordPage) -> Result<bool, Fault>,
    ) -> Result<(), Fault>;
    /// Every hit of one search, its query sent to a server verbatim, with
    /// what the answer leaves out where the store can say so.
    fn search(&self, query: &RecordQuery) -> Result<RecordAnswer, Fault>;
    /// One part of a restore, a probe, a commit or a discard (operator).
    fn restore(&self, id: &str, restore: Restore) -> Result<Restored, Fault>;
    /// One page of the stale-draft sweep: at most `limit` conversations
    /// after `cursor`, removed when `write` (operator).
    fn sweep(&self, limit: usize, cursor: Option<&str>, write: bool) -> Result<SweepPage, Fault>;
    /// One step of the search indexer, about `bytes` of text (operator).
    fn index(&self, _bytes: u64) -> Result<Indexed, Fault> {
        Err(Error::from(PostgresStore::search_absent()).into())
    }
}

/// A store's records while it keeps records now.
pub struct Keeper<'a> {
    kept: Kept<'a>,
}

enum Kept<'a> {
    File(&'a FileStore, limits::Records),
    Postgres(&'a PostgresStore, limits::Records),
    Remote(&'a RemoteStore),
    Sealed(&'a SealedStore),
}

impl Source {
    /// The store `selection` names, opened once. A profile is refused: its
    /// records go through its history source under its authority
    /// (`Resolved::open_history`), and never to a restore or the sweep.
    pub fn open(selection: &Selection) -> Result<Self, StoreError> {
        Ok(match selection {
            Selection::File(root) => Self::File(FileStore::open(root)?),
            Selection::Postgres { dsn, schema } => {
                Self::Postgres(Box::new(PostgresStore::open(dsn, schema)?))
            }
            Selection::Remote { url, token } => {
                Self::Remote(Box::new(RemoteStore::connect(url, token)?))
            }
            Selection::Profile(_) => {
                let why = "a profile's records are reached only through its history source";
                return Err(MemoryError::configuration(why).into());
            }
        })
    }

    pub fn state(&self) -> &dyn State {
        match self {
            Self::File(store) => store,
            Self::Postgres(store) => store.as_ref(),
            Self::Remote(store) => store.as_ref(),
            Self::Sealed(store) => store.as_ref(),
        }
    }

    /// The records side when the store keeps records now: a FileStore after
    /// `neosian records enable`, Postgres with its extension, a server whose
    /// handshake declared turn records version 1. A local store's record
    /// settings are read only then.
    pub fn keeper(&self) -> Result<Option<Keeper<'_>>, Error> {
        match self {
            Self::File(store) => reader::file(store),
            Self::Postgres(store) => reader::postgres(store),
            Self::Remote(store) => Ok(reader::remote(store)),
            Self::Sealed(store) => Ok(Some(Keeper {
                kept: Kept::Sealed(store),
            })),
        }
    }

    /// What a store that keeps no records refuses a record method with.
    pub fn absent(&self) -> Error {
        match self {
            Self::File(_) => FileStore::records_absent().into(),
            Self::Postgres(_) => PostgresStore::records_absent().into(),
            Self::Remote(_) | Self::Sealed(_) => {
                MemoryError::configuration(Failure::Unsupported.to_string()).into()
            }
        }
    }
}

impl Records for Keeper<'_> {
    fn write(&self, id: &str, write: Write) -> Result<Written, Fault> {
        match &self.kept {
            Kept::File(store, limits) => Ok(store.write_records(id, write, limits)?),
            Kept::Postgres(store, limits) => Ok(store.write_records(id, write, limits)?),
            Kept::Remote(store) => store.write_records(id, &write).map_err(Fault::Remote),
            Kept::Sealed(store) => Ok(store.write_part(id, &write)?),
        }
    }

    fn read(
        &self,
        id: &str,
        read: &RecordRead,
        visit: &mut dyn FnMut(RecordPage) -> Result<bool, Fault>,
    ) -> Result<(), Fault> {
        match &self.kept {
            Kept::File(store, _) => paged(id, read, visit, &mut |read, items| {
                store.read_records(id, read, items)
            }),
            Kept::Postgres(store, _) => paged(id, read, visit, &mut |read, items| {
                store.read_records(id, read, items)
            }),
            Kept::Sealed(store) => {
                // Its files answer, once they have what other computers wrote.
                let mut answer = Ok(());
                let scope = scope_of(id).map_err(Error::from)?;
                let found = store.conversations(&scope, |files| {
                    answer = paged(id, read, visit, &mut |read, items| {
                        files.read_records(id, read, items)
                    });
                    Ok(())
                });
                found.map_err(Error::from)?;
                answer
            }
            Kept::Remote(store) => {
                // The visitor's own fault stops the read and is answered as
                // it was raised, never as the server's.
                let mut raised = None;
                let read = store.read_records(id, read, &mut |page| {
                    visit(page).or_else(|fault| {
                        raised = Some(fault);
                        Ok(false)
                    })
                });
                match raised {
                    Some(fault) => Err(fault),
                    None => read.map_err(Fault::Remote),
                }
            }
        }
    }

    fn search(&self, query: &RecordQuery) -> Result<RecordAnswer, Fault> {
        // A local store folds the query's terms itself; its selection is
        // the request's.
        let local = |query: &RecordQuery| {
            let (order, kinds) = (query.order.unwrap_or(Order::Newest), query.kinds.clone());
            let (since, before) = (query.since.clone(), query.before.clone());
            let limit = query.limit.unwrap_or(HITS);
            let mut search = RecordSearch::new(&query.query, kinds, order, since, before, limit)
                .map_err(Error::Value)?;
            search.conversations = query.conversations.clone();
            Ok::<_, Error>(search)
        };
        match &self.kept {
            Kept::File(store, _) => Ok(store.search_records(&local(query)?)?.into()),
            Kept::Postgres(store, _) => {
                let mut search = local(query)?;
                search.partial = store.supports_record_search()?;
                Ok(store.answer_records(&search)?)
            }
            Kept::Remote(store) => store.answer_records(query).map_err(Fault::Remote),
            Kept::Sealed(store) => {
                let search = local(query)?;
                let ids = search.conversations.as_deref().unwrap_or_default();
                let found = match scope_of_all(ids).map_err(Error::from)? {
                    Some(scope) => {
                        store.conversations(&scope, |files| files.search_records(&search))
                    }
                    None => Ok(vec![]),
                };
                Ok(found.map_err(Error::from)?.into())
            }
        }
    }

    fn restore(&self, id: &str, restore: Restore) -> Result<Restored, Fault> {
        match &self.kept {
            Kept::File(store, limits) => Ok(store.restore_records(id, restore, limits)?),
            Kept::Postgres(store, limits) => Ok(store.restore_records(id, restore, limits)?),
            Kept::Remote(store) => store.restore_records(id, &restore).map_err(Fault::Remote),
            Kept::Sealed(_) => Err(SealedStore::absent().into()),
        }
    }

    fn sweep(&self, limit: usize, cursor: Option<&str>, write: bool) -> Result<SweepPage, Fault> {
        match &self.kept {
            Kept::File(store, _) => Ok(store.sweep_records(limit, cursor, write)?),
            Kept::Postgres(store, _) => Ok(store.sweep_records(limit, cursor, write)?),
            Kept::Remote(store) => store
                .sweep_records(limit, cursor, write)
                .map_err(Fault::Remote),
            // Drafts end where the log says it, and on every computer there.
            Kept::Sealed(_) => Err(SealedStore::absent().into()),
        }
    }

    fn index(&self, bytes: u64) -> Result<Indexed, Fault> {
        match &self.kept {
            Kept::File(..) | Kept::Sealed(_) => {
                Err(Error::from(PostgresStore::search_absent()).into())
            }
            Kept::Postgres(store, _) => Ok(store.index_records(bytes)?),
            Kept::Remote(store) => store.index_records(bytes).map_err(Fault::Remote),
        }
    }
}

type PageOf<'a> = dyn FnMut(
        &RecordRead,
        &mut dyn FnMut(ReadItem) -> Result<(), Error>,
    ) -> Result<Option<ReadPosition>, Error>
    + 'a;

/// A local store's read as a server answers it, a page at a time: each
/// page's headers and records, and the continuation the store's position
/// encodes under the request's fingerprint.
fn paged(
    id: &str,
    read: &RecordRead,
    visit: &mut dyn FnMut(RecordPage) -> Result<bool, Fault>,
    page_of: &mut PageOf<'_>,
) -> Result<(), Fault> {
    let page_bytes = read.page_bytes.min(limits::page_bytes()?);
    let mut read = RecordRead {
        page_bytes,
        ..read.clone()
    };
    loop {
        let (mut turns, mut records) = (Vec::new(), Vec::new());
        let next = page_of(&read, &mut |item| {
            match item {
                ReadItem::Header(header) => turns.push(header),
                ReadItem::Record {
                    turn,
                    record,
                    tail,
                    truncated,
                } => records.push(Answered {
                    turn,
                    record,
                    tail,
                    truncated,
                }),
            }
            Ok(())
        })?;
        let continuation = next.map(|at| at.encode(&read.fingerprint(id)));
        let page = RecordPage {
            turns,
            records,
            continuation: continuation.clone(),
        };
        let more = visit(page)?;
        match continuation {
            Some(token) if more => read.continuation = Some(token),
            _ => return Ok(()),
        }
    }
}
