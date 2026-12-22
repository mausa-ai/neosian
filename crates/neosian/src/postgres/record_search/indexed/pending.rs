//! Turns the indexer has not finished are read directly and matched on the
//! pieces it will write, so a turn is found the moment it is stored.
use super::{Scope, placed};
use crate::conversation::Error;
use crate::conversation::rank::Order;
use crate::conversation::turn_records::{Kind, Pieces};
use crate::postgres::record_search::Candidates;
use crate::postgres::{connection::failure, sql};
use tokio_postgres::Row;

/// Records read at once, at most 64 KiB of text each.
const RECORDS: i32 = 16;

/// The number of turns left unread.
pub(super) async fn offer(scope: &Scope<'_, '_>, rank: &mut Candidates) -> Result<u64, Error> {
    let tx = scope.cx.tx;
    let turns = scope
        .rows(
            sql!("search/turns"),
            &[&scope.ids, &scope.since, &scope.before, &false],
        )
        .await?;
    if turns.is_empty() {
        return Ok(0);
    }
    let query = sql!("search/pending").replace("{{schema}}", scope.cx.schema);
    let records = tx.prepare(&query).await.map_err(failure)?;
    let mut left = if scope.cx.search.partial {
        scope.cx.reach.pending
    } else {
        scope.cx.reach.pending_complete
    };
    let mut unread = 0;
    for turn in &turns {
        let bytes: i64 = turn.try_get("bytes").map_err(failure)?;
        if bytes > left {
            unread += 1;
            continue;
        }
        left -= bytes;
        let id: &str = turn.try_get("conversation_id").map_err(failure)?;
        let owner: i64 = turn.try_get("owner").map_err(failure)?;
        let part: i32 = turn.try_get("part").map_err(failure)?;
        let portal = tx
            .bind(&records, &[&id, &owner, &part, &scope.kinds])
            .await
            .map_err(failure)?;
        loop {
            let found = tx.query_portal(&portal, RECORDS).await.map_err(failure)?;
            for record in &found {
                scope.offer_stored(turn, record, rank)?;
            }
            if found.len() < RECORDS as usize {
                break;
            }
        }
    }
    Ok(unread)
}

impl Scope<'_, '_> {
    fn offer_stored(&self, turn: &Row, record: &Row, rank: &mut Candidates) -> Result<(), Error> {
        let kind: &str = record.try_get("kind").map_err(failure)?;
        let name: Option<&str> = record.try_get("name").map_err(failure)?;
        let text: &str = record.try_get("text").map_err(failure)?;
        let one = Pieces::of(name.filter(|_| kind == Kind::ToolCall.as_str()), text);
        let counts = one.counts(self.terms());
        let facts = match self.cx.search.order {
            Order::Newest if counts.iter().all(|count| *count > 0) => None,
            Order::Relevance if counts.iter().any(|count| *count > 0) => Some((counts, one.length)),
            _ => return Ok(()),
        };
        let id: &str = turn.try_get("conversation_id").map_err(failure)?;
        let number: i32 = turn.try_get("turn").map_err(failure)?;
        let seq: i32 = record.try_get("seq").map_err(failure)?;
        let created = placed(turn, id, number)?;
        rank.offer(id, created, number as u64, seq as u64, false, facts)
    }
}
