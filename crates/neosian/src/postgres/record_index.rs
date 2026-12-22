//! Record search extension 1: detecting it, and filling it from the turns
//! that wait. Indexing never runs in the request that stores a turn; a turn
//! is searched directly until its pieces are written (`record_search`).

pub(super) mod blocks;

use blocks::Blocks;
use tokio_postgres::Transaction;

use super::{PostgresStore, connection::failure, sql};
use crate::conversation::Error;
use crate::conversation::turn_records::{Indexed, Kind, Pieces};
use crate::store::error::{Error as StoreError, MemoryError};

/// Text indexed in one transaction. An erasure waits for at most this much,
/// and a stopped indexer repeats at most this much.
const COMMIT: u64 = 1 << 20;
/// Records read at once, at most 64 KiB of text each.
const RECORDS: i32 = 8;

struct Taken {
    id: String,
    turn: i32,
    next: i32,
    owner: i64,
    part: i32,
    records: i32,
}

#[derive(Default)]
struct Rows {
    seqs: Vec<i32>,
    pieces: Vec<i32>,
    kinds: Vec<String>,
    lengths: Vec<i64>,
    folded: Vec<String>,
}

impl PostgresStore {
    /// What a record search operation answers without the extension.
    pub(crate) fn search_absent() -> MemoryError {
        MemoryError::configuration(
            "record search is not enabled on this store; install Postgres record search extension 1",
        )
    }

    /// Detected once, as the records extension is: an operator restarts the
    /// servers after installing it.
    pub fn supports_record_search(&self) -> Result<bool, StoreError> {
        if let Some(&supported) = self.search.get() {
            return Ok(supported);
        }
        let supported = self.supports_records()?
            && match self.pool.catalog_flags(sql!("search/detect"))? {
                0 => false,
                2 if self.pool.catalog_flags(sql!("search/version"))? == 1 => true,
                2 => {
                    let why = "unsupported Postgres record search extension";
                    return Err(MemoryError::configuration(why).into());
                }
                _ => {
                    let why = "incomplete Postgres record search extension: a table or its SELECT grant is missing";
                    return Err(MemoryError::configuration(why).into());
                }
            };
        Ok(*self.search.get_or_init(|| supported))
    }

    /// Index waiting turns, the newest first, until about `bytes` of text
    /// were read or none is left. A turn stops and resumes between records.
    pub fn index_records(&self, bytes: u64) -> Result<Indexed, Error> {
        Indexed::check(bytes).map_err(Error::Value)?;
        self.require_records()?;
        if !self.supports_record_search()? {
            return Err(Self::search_absent().into());
        }
        let mut total = Indexed::default();
        loop {
            let most = COMMIT.min(bytes - total.bytes);
            let (done, empty) = self
                .pool
                .plain_transaction(async |tx| self.index_batch(tx, most).await)?;
            total.turns += done.turns;
            total.records += done.records;
            total.bytes += done.bytes;
            if empty {
                return Ok(total);
            }
            if total.bytes >= bytes {
                let waiting = sql!("search/index_waiting");
                total.more = self.one(waiting, serde_json::json!({}), false)?["waiting"] == true;
                return Ok(total);
            }
        }
    }

    async fn index_batch(&self, tx: &Transaction<'_>, most: u64) -> Result<(Indexed, bool), Error> {
        let render = |text: &str| text.replace("{{schema}}", self.pool.schema());
        let rows = tx
            .query(&render(sql!("search/index_take")), &[])
            .await
            .map_err(failure)?;
        let read = tx.prepare(&render(sql!("search/index_read"))).await;
        let write = tx.prepare(&render(sql!("search/index_write"))).await;
        let block = tx.prepare(&render(sql!("search/index_blocks"))).await;
        let mark = tx.prepare(&render(sql!("search/index_mark"))).await;
        let (read, write, block, mark) = (
            read.map_err(failure)?,
            write.map_err(failure)?,
            block.map_err(failure)?,
            mark.map_err(failure)?,
        );
        let mut batch = Indexed::default();
        for row in &rows {
            if batch.bytes >= most {
                break;
            }
            let mut taken = Taken {
                id: row.try_get("conversation_id").map_err(failure)?,
                turn: row.try_get("turn").map_err(failure)?,
                next: row.try_get("next_seq").map_err(failure)?,
                owner: row.try_get("owner").map_err(failure)?,
                part: row.try_get("part").map_err(failure)?,
                records: row.try_get("records").map_err(failure)?,
            };
            let mut blocks = Blocks::default();
            while taken.next < taken.records && batch.bytes < most {
                let end = taken.next.saturating_add(RECORDS).min(taken.records);
                let found = tx
                    .query(
                        &read,
                        &[&taken.id, &taken.owner, &taken.part, &taken.next, &end],
                    )
                    .await
                    .map_err(failure)?;
                let mut out = Rows::default();
                for record in &found {
                    batch.bytes += out.add(record, &mut blocks)?;
                    batch.records += 1;
                }
                if !out.seqs.is_empty() {
                    tx.execute(
                        &write,
                        &[
                            &taken.id,
                            &taken.turn,
                            &out.seqs,
                            &out.pieces,
                            &out.kinds,
                            &out.lengths,
                            &out.folded,
                        ],
                    )
                    .await
                    .map_err(failure)?;
                }
                taken.next = end;
            }
            blocks.close();
            if !blocks.seqs.is_empty() {
                tx.execute(
                    &block,
                    &[
                        &taken.id,
                        &taken.turn,
                        &blocks.seqs,
                        &blocks.pieces,
                        &blocks.last_seqs,
                        &blocks.last_pieces,
                        &blocks.grams,
                    ],
                )
                .await
                .map_err(failure)?;
            }
            let done = taken.next >= taken.records;
            batch.turns += u64::from(done);
            tx.execute(&mark, &[&taken.id, &taken.turn, &taken.next, &done])
                .await
                .map_err(failure)?;
        }
        Ok((batch, rows.is_empty()))
    }
}

impl Rows {
    /// The pieces of one stored record, none for a kind that is not
    /// searched; the bytes it held, at least one so that a batch ends.
    fn add(&mut self, row: &tokio_postgres::Row, blocks: &mut Blocks) -> Result<u64, Error> {
        let kind: &str = row.try_get("kind").map_err(failure)?;
        let text: &str = row.try_get("text").map_err(failure)?;
        let Some(kind) = Kind::parse(kind).filter(|kind| kind.searchable()) else {
            return Ok(1);
        };
        let name: Option<&str> = row.try_get("name").map_err(failure)?;
        let one = Pieces::of(name.filter(|_| kind == Kind::ToolCall), text);
        let seq: i32 = row.try_get("seq").map_err(failure)?;
        for (piece, folded) in one.pieces {
            blocks.add(seq, piece, &folded);
            self.seqs.push(seq);
            self.pieces.push(piece);
            self.kinds.push(kind.as_str().to_owned());
            self.lengths.push(one.length as i64);
            self.folded.push(folded);
        }
        Ok(text.len().max(1) as u64)
    }
}
