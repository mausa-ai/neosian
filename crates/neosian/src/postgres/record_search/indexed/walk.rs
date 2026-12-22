//! Read a scope's pieces from the newest turn back.
use super::{Scope, placed};
use crate::conversation::Error;
use crate::conversation::rank::Order;
use crate::conversation::turn_records::Coverage;
use crate::postgres::record_search::Candidates;
use crate::postgres::{connection::failure, sql};
use tokio_postgres::Row;

/// Stored turn bytes, and turns, read by one statement.
const BATCH: i64 = 8 << 20;
const TURNS: usize = 512;

#[derive(Default)]
struct Batch {
    ids: Vec<String>,
    turns: Vec<i32>,
    created: Vec<i64>,
    bytes: i64,
}

impl Scope<'_, '_> {
    /// Offers every record of the turns read that the order selects. Newest
    /// order ends early once it holds a full answer: no later turn enters it.
    pub(super) async fn walk(
        &self,
        rank: &mut Candidates,
        coverage: &mut Coverage,
    ) -> Result<(), Error> {
        let rows = self
            .rows(
                sql!("search/turns"),
                &[&self.ids, &self.since, &self.before, &true],
            )
            .await?;
        let (mut read, mut hits, mut reached) = (0, 0, None);
        let mut rows = rows.iter().peekable();
        while rows.peek().is_some() {
            if self.cx.search.order == Order::Newest && hits >= self.cx.search.limit {
                break;
            }
            let mut batch = Batch::default();
            while let Some(row) = rows.peek()
                && batch.takes(row, self.cx.reach.walk - read, read == 0)?
            {
                batch.push(row)?;
                rows.next();
            }
            if batch.ids.is_empty() {
                return self.stopped(reached, coverage);
            }
            hits += self.read(&batch, rank).await?;
            read += batch.bytes;
            reached = batch.created.last().copied();
        }
        self.filled(hits, coverage);
        Ok(())
    }

    async fn read(&self, batch: &Batch, rank: &mut Candidates) -> Result<usize, Error> {
        let terms = self.terms();
        let rows = self
            .rows(
                sql!("search/walk"),
                &[&batch.ids, &batch.turns, &self.kinds, &terms],
            )
            .await?;
        let newest = self.cx.search.order == Order::Newest;
        // The rows of one record are consecutive, one for each word it holds.
        let place = |row: &Row| {
            let n: i64 = row.try_get("n").map_err(failure)?;
            let seq: i32 = row.try_get("seq").map_err(failure)?;
            Ok::<_, std::io::Error>((n as usize - 1, seq))
        };
        let (mut at, mut hits) = (0, 0);
        while at < rows.len() {
            let (turn, seq) = place(&rows[at])?;
            let length: i64 = rows[at].try_get("length").map_err(failure)?;
            let (mut counts, mut held) = (vec![0; terms.len()], 0);
            while at < rows.len() && place(&rows[at])? == (turn, seq) {
                let term: i64 = rows[at].try_get("i").map_err(failure)?;
                let count: i64 = rows[at].try_get("count").map_err(failure)?;
                counts[term as usize - 1] = u32::try_from(count).unwrap_or(u32::MAX);
                held += 1;
                at += 1;
            }
            if newest && held < terms.len() {
                continue;
            }
            hits += 1;
            rank.offer(
                &batch.ids[turn],
                batch.created[turn],
                batch.turns[turn] as u64,
                seq as u64,
                false,
                (!newest).then_some((counts, length as u64)),
            )?;
        }
        Ok(hits)
    }
}

impl Batch {
    /// Whether the next turn belongs here. The scope's newest turn is
    /// always read, however large it is.
    fn takes(&self, row: &Row, left: i64, newest: bool) -> Result<bool, Error> {
        let bytes: i64 = row.try_get("bytes").map_err(failure)?;
        if self.ids.is_empty() {
            return Ok(bytes <= left || newest);
        }
        let held = self.bytes + bytes;
        Ok(self.ids.len() < TURNS && held <= BATCH && held <= left)
    }

    fn push(&mut self, row: &Row) -> Result<(), Error> {
        let id: String = row.try_get("conversation_id").map_err(failure)?;
        let turn = row.try_get("turn").map_err(failure)?;
        self.created.push(placed(row, &id, turn)?);
        self.ids.push(id);
        self.turns.push(turn);
        self.bytes += row.try_get::<_, i64>("bytes").map_err(failure)?;
        Ok(())
    }
}
