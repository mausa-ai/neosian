//! Record search over extension 1's pieces. The work is bounded whatever
//! the scope holds and whatever other conversations the store keeps:
//!
//! - turns not indexed yet are read directly, the newest first (`pending`);
//! - a word of three bytes or more is looked for in the fingerprints of the
//!   scope's blocks, and only the blocks they name are read;
//! - a scope of at most `Reach::walk` bytes is read whole when a word is
//!   shorter or in many blocks, so its answer is always complete;
//! - in a larger scope such a word is left out beside a rarer one, and alone
//!   it is searched for from the newest turn back, no further than that;
//! - past `Reach::scan` bytes the scope's oldest turns are not looked at.
//!
//! What was left out is the answer's coverage. A request that did not ask
//! for `partial` is refused instead of answered with less.
mod pending;
mod walk;

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};

use tokio_postgres::{Row, types::ToSql};

use super::{Candidates, Context};
use crate::conversation::rank::Order;
use crate::conversation::turn_records::Coverage;
use crate::conversation::{Error, Refused};
use crate::limits;
use crate::postgres::record_index::blocks::{held, windows};
use crate::postgres::{connection::failure, sql};
use crate::store::time::Stamp;

/// How much one search reads, however much its scope holds.
#[derive(Clone, Copy)]
pub(in crate::postgres) struct Reach {
    /// Stored turn bytes whose fingerprints are looked at.
    pub scan: i64,
    /// Stored turn bytes read from pieces.
    pub walk: i64,
    /// A word in more blocks than this selects no record in a large scope.
    pub selective: i64,
    /// Blocks all the words looked up may be in together.
    pub blocks: i64,
    /// Stored turn bytes read directly from turns not indexed yet, and as
    /// many as a complete answer reads before it is refused.
    pub pending: i64,
    pub pending_complete: i64,
}

impl Default for Reach {
    fn default() -> Self {
        Self {
            scan: 1 << 30,
            walk: 64 << 20,
            selective: 2_048,
            blocks: 4_096,
            pending: 16 << 20,
            pending_complete: 64 << 20,
        }
    }
}

/// Records whose remaining words are checked at once.
const CHECKED: usize = 128;

pub(super) struct Scope<'a, 'c> {
    cx: &'a Context<'a, 'c>,
    ids: Vec<String>,
    /// The first turn of each conversation whose fingerprints are looked at.
    firsts: Vec<i32>,
    /// The stored size of the turns in scope.
    bytes: i64,
    kinds: Vec<&'static str>,
    since: Option<String>,
    before: Option<String>,
}

/// A record found by its words; `counts` follows the search's terms.
struct Found {
    id: String,
    turn: i32,
    seq: i32,
    created: i64,
    length: i64,
    counts: Vec<u32>,
}

/// A record's place as a query's columns name it, once its turn's rows agree.
fn placed(row: &Row, id: &str, turn: i32) -> Result<i64, Error> {
    if !row.try_get::<_, bool>("valid").map_err(failure)? {
        let why = format!("turn {turn}: invalid record mapping");
        return Err(Refused::format_unsupported(id, &why).into());
    }
    Ok(row.try_get("created").map_err(failure)?)
}

pub(super) async fn offer(cx: &Context<'_, '_>, rank: &mut Candidates) -> Result<Coverage, Error> {
    // The plan must not depend on table statistics: a table scan would read
    // every conversation in the store. Compiling a statement takes longer
    // than running it here.
    let planner = |setting| async move { cx.tx.batch_execute(setting).await.map_err(failure) };
    planner("SET LOCAL enable_seqscan = off; SET LOCAL jit = off").await?;
    let mut scope = Scope::of(cx).await?;
    let mut coverage = Coverage {
        unindexed: pending::offer(&scope, rank).await?,
        ..Coverage::default()
    };
    if coverage.unindexed > 0 && !cx.search.partial {
        return Err(Error::Value(limits::unindexed(coverage.unindexed)));
    }
    scope.narrow(&mut coverage).await?;
    match cx.search.order {
        Order::Relevance => scope.relevance(rank, &mut coverage).await?,
        Order::Newest => scope.newest(rank, &mut coverage).await?,
    }
    planner("SET LOCAL enable_seqscan = on").await?;
    Ok(coverage)
}

impl<'a, 'c> Scope<'a, 'c> {
    async fn of(cx: &'a Context<'a, 'c>) -> Result<Self, Error> {
        let stamp = |bound: Option<i64>| bound.map(|at| Stamp::from_micros(at).z());
        let mut scope = Self {
            cx,
            ids: Vec::new(),
            firsts: Vec::new(),
            bytes: 0,
            kinds: cx.search.kinds.iter().map(|kind| kind.as_str()).collect(),
            since: stamp(cx.search.bounds.0),
            before: stamp(cx.search.bounds.1),
        };
        scope.ids = match &cx.search.conversations {
            Some(ids) => ids.clone(),
            None => scope
                .rows(sql!("search/conversations"), &[])
                .await?
                .iter()
                .map(|row| row.try_get("conversation_id").map_err(failure))
                .collect::<Result<_, _>>()?,
        };
        scope.ids.sort_unstable();
        scope.ids.dedup();
        scope.firsts = vec![0; scope.ids.len()];
        let bounds: [&(dyn ToSql + Sync); 3] = [&scope.ids, &scope.since, &scope.before];
        let rows = scope.rows(sql!("search/scope"), &bounds).await?;
        scope.bytes = rows[0].try_get("bytes").map_err(failure)?;
        Ok(scope)
    }

    /// Keep the newest `Reach::scan` bytes of a larger scope.
    async fn narrow(&mut self, coverage: &mut Coverage) -> Result<(), Error> {
        if self.bytes <= self.cx.reach.scan {
            return Ok(());
        }
        let turns = self
            .rows(
                sql!("search/turns"),
                &[&self.ids, &self.since, &self.before, &true],
            )
            .await?;
        let mut left = self.cx.reach.scan;
        let mut kept: BTreeMap<String, i32> = BTreeMap::new();
        let mut reached = None;
        for turn in &turns {
            left -= turn.try_get::<_, i64>("bytes").map_err(failure)?;
            if left < 0 && reached.is_some() {
                self.stopped(reached, coverage)?;
                break;
            }
            // A restored turn can be newer than one with a higher number.
            let number: i32 = turn.try_get("turn").map_err(failure)?;
            kept.entry(turn.try_get("conversation_id").map_err(failure)?)
                .and_modify(|first| *first = number.min(*first))
                .or_insert(number);
            reached = Some(turn.try_get("created").map_err(failure)?);
        }
        (self.ids, self.firsts) = kept.into_iter().unzip();
        Ok(())
    }

    async fn rows(&self, query: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>, Error> {
        let query = query.replace("{{schema}}", self.cx.schema);
        Ok(self.cx.tx.query(&query, params).await.map_err(failure)?)
    }

    fn terms(&self) -> &'a [String] {
        &self.cx.search.terms
    }

    /// Whether the scope is small enough to read whole.
    fn small(&self) -> bool {
        self.bytes <= self.cx.reach.walk
    }

    /// The terms that fingerprints can answer for, each with its condition.
    fn looked_up(&self) -> Vec<(usize, String)> {
        let terms = self.terms().iter().enumerate();
        terms
            .filter_map(|(at, term)| Some((at, held(&windows(term))?)))
            .collect()
    }

    /// The terms that fingerprints can answer for, each with the number of
    /// blocks that can hold it, fewest first.
    async fn counted(&self) -> Result<Vec<(i64, (usize, String))>, Error> {
        let terms = self.looked_up();
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let counts: Vec<String> = terms
            .iter()
            .map(|(_, held)| format!("count(*) FILTER (WHERE {held})"))
            .collect();
        let query = sql!("search/breadth").replace("{{counts}}", &counts.join(", "));
        let rows = self.rows(&query, &[&self.ids, &self.firsts]).await?;
        let counts: Vec<i64> = rows[0].try_get("blocks").map_err(failure)?;
        let mut found: Vec<_> = counts.into_iter().zip(terms).collect();
        found.sort_unstable();
        Ok(found)
    }

    /// The terms to look up: each in at most `Reach::selective` blocks, and
    /// all of them in at most `Reach::blocks`.
    async fn selective(&self) -> Result<Vec<(usize, String)>, Error> {
        let mut found = self.counted().await?;
        found.retain(|(blocks, _)| *blocks <= self.cx.reach.selective);
        let mut left = self.cx.reach.blocks;
        found.retain(|(blocks, _)| {
            left -= blocks;
            left >= 0
        });
        Ok(found.into_iter().map(|(_, term)| term).collect())
    }

    /// The records holding any of `chosen`, with the count of each. With
    /// `most`, a scope of more records than that is cut there.
    async fn matches(
        &self,
        chosen: &[(usize, String)],
        most: Option<usize>,
    ) -> Result<Vec<Found>, Error> {
        let any: Vec<&str> = chosen.iter().map(|(_, held)| held.as_str()).collect();
        let query = sql!("search/matches").replace("{{held}}", &any.join(" OR "));
        let words: Vec<&String> = chosen.iter().map(|(at, _)| &self.terms()[*at]).collect();
        // One row for each word of a record.
        let most = most.map(|records| (records * chosen.len()) as i64);
        let rows = self
            .rows(
                &query,
                &[
                    &self.ids,
                    &self.firsts,
                    &words,
                    &self.kinds,
                    &self.since,
                    &self.before,
                    &most,
                ],
            )
            .await?;
        let mut found: HashMap<(String, i32, i32), Found> = HashMap::new();
        for row in &rows {
            let id: String = row.try_get("conversation_id").map_err(failure)?;
            let turn = row.try_get("turn").map_err(failure)?;
            let seq = row.try_get("seq").map_err(failure)?;
            let word: i64 = row.try_get("i").map_err(failure)?;
            let count: i64 = row.try_get("count").map_err(failure)?;
            let one = match found.entry((id, turn, seq)) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => {
                    let id = entry.key().0.clone();
                    let created = placed(row, &id, turn)?;
                    let length = row.try_get("length").map_err(failure)?;
                    let counts = vec![0; self.terms().len()];
                    entry.insert(Found {
                        id,
                        turn,
                        seq,
                        created,
                        length,
                        counts,
                    })
                }
            };
            one.counts[chosen[word as usize - 1].0] = u32::try_from(count).unwrap_or(u32::MAX);
        }
        Ok(found.into_values().collect())
    }

    async fn relevance(&self, rank: &mut Candidates, coverage: &mut Coverage) -> Result<(), Error> {
        let terms = self.terms();
        let partial = self.cx.search.partial;
        // An exact answer takes every word that can be looked up, and is
        // refused before it reads more blocks of a large scope than a
        // partial one would.
        let chosen = if partial {
            self.selective().await?
        } else {
            let counted = self.counted().await?;
            let blocks: i64 = counted.iter().map(|(blocks, _)| blocks).sum();
            if blocks > self.cx.reach.blocks && !self.small() {
                return Err(Error::Value(limits::unread()));
            }
            counted.into_iter().map(|(_, term)| term).collect()
        };
        if chosen.len() < terms.len() {
            if chosen.is_empty() || self.small() {
                return self.walk(rank, coverage).await;
            }
            if !partial {
                return Err(Error::Value(limits::unread()));
            }
        }
        let most = (!partial).then_some(self.cx.maximum + 1);
        for one in self.matches(&chosen, most).await? {
            let facts = Some((one.counts, one.length as u64));
            rank.offer(
                &one.id,
                one.created,
                one.turn as u64,
                one.seq as u64,
                false,
                facts,
            )?;
        }
        coverage.skipped = (0..terms.len())
            .filter(|at| chosen.iter().all(|(taken, _)| taken != at))
            .map(|at| terms[at].clone())
            .collect();
        Ok(())
    }

    async fn newest(&self, rank: &mut Candidates, coverage: &mut Coverage) -> Result<(), Error> {
        let chosen = self.selective().await?;
        if chosen.is_empty() {
            return self.walk(rank, coverage).await;
        }
        let mut found = self.matches(&chosen, None).await?;
        found.retain(|one| chosen.iter().all(|(at, _)| one.counts[*at] > 0));
        found.sort_unstable_by(|a, b| {
            (b.created, &b.id, b.turn, a.seq).cmp(&(a.created, &a.id, a.turn, b.seq))
        });
        let rest: Vec<&String> = (0..self.terms().len())
            .filter(|at| chosen.iter().all(|(taken, _)| taken != at))
            .map(|at| &self.terms()[at])
            .collect();
        let (mut read, mut hits, mut reached) = (0, 0, None);
        for batch in found.chunks(CHECKED) {
            if hits >= self.cx.search.limit {
                break;
            }
            if read > self.cx.reach.walk {
                return self.stopped(reached, coverage);
            }
            let held = self.holding(batch, &rest).await?;
            for at in &held {
                let one = &batch[*at];
                rank.offer(
                    &one.id,
                    one.created,
                    one.turn as u64,
                    one.seq as u64,
                    false,
                    None,
                )?;
            }
            hits += held.len();
            read += batch.iter().map(|one| one.length).sum::<i64>();
            reached = batch.last().map(|one| one.created);
        }
        self.filled(hits, coverage);
        Ok(())
    }

    /// Under newest order a full answer is whole: no older turn enters it.
    fn filled(&self, hits: usize, coverage: &mut Coverage) {
        if self.cx.search.order == Order::Newest && hits >= self.cx.search.limit {
            coverage.since = None;
        }
    }

    /// The positions in `batch` of the records that hold every word of `rest`.
    async fn holding(&self, batch: &[Found], rest: &[&String]) -> Result<Vec<usize>, Error> {
        if rest.is_empty() {
            return Ok((0..batch.len()).collect());
        }
        let ids: Vec<&str> = batch.iter().map(|one| one.id.as_str()).collect();
        let turns: Vec<i32> = batch.iter().map(|one| one.turn).collect();
        let seqs: Vec<i32> = batch.iter().map(|one| one.seq).collect();
        let rows = self
            .rows(sql!("search/verify"), &[&ids, &turns, &seqs, &rest])
            .await?;
        rows.iter()
            .map(|row| {
                let n: i64 = row.try_get("n").map_err(failure)?;
                Ok(n as usize - 1)
            })
            .collect()
    }

    /// The search ends before the oldest turn: said in a partial answer,
    /// and refused in any other.
    fn stopped(&self, reached: Option<i64>, coverage: &mut Coverage) -> Result<(), Error> {
        if !self.cx.search.partial {
            return Err(Error::Value(limits::unread()));
        }
        coverage.since = reached.map(Stamp::from_micros);
        Ok(())
    }
}
