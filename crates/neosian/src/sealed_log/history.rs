//! The conversations of one project, in files here and as a log on the host (DESIGN
//! §40.60). Parts of turns come in from several computers at once, and nobody waits for
//! another: the log's own order is the one that every computer applies.

use std::ops::Range;
use std::path::PathBuf;

use super::chain::{At, Stop};
use super::entry::{close, key_number};
use super::follow::{Error, Files, Follow, Read, Result, Wanted};
use super::keeper::INSTEAD;
use super::said::{HistoryChange, Part, Said};
use crate::conversation::Error as TurnError;
use crate::conversation::rows_header::RecordHeader;
use crate::conversation::turn_records::{TurnRecord, Write, Written};
use crate::limits::Records;
use crate::store::erasure::selection;
use crate::store::error::Error as StoreError;
use crate::store::fileio::{atomic_write, private_mkdir};
use crate::store::time::Stamp;
use crate::store::{Applied, Doing, FileStore};

/// The same on every computer: one that took less would have other turns than the rest.
const LIMITS: Records = Records {
    draft_seconds: 86_400,
    max_turn_bytes: 64 << 20,
    max_record_turn_bytes: 1 << 30,
};

/// The most text in one entry, so that it fits however little it shrinks.
const PART_BYTES: usize = 512 << 10;

pub struct Turns<'a> {
    pub files: &'a FileStore,
    /// The file that says how far the log is applied.
    pub read: PathBuf,
}

pub type History<'a> = Follow<'a, Turns<'a>>;

/// What an entry did to the files here.
pub enum Done {
    Part(std::result::Result<Written, TurnError>),
    Erased(usize),
    Nothing,
}

/// Who did it, where that was said.
fn who(by: &str) -> Option<&str> {
    Some(by).filter(|by| !by.is_empty())
}

/// Turns that were erased before stay as they are.
fn erase(files: &FileStore, id: &str, turns: Option<&[u64]>, by: &str) -> Result<usize> {
    let Some(named) = turns else {
        return Ok(files.redact_turns(id, None, None, who(by))?);
    };
    let standing = files.standing_turns(id)?.into_iter();
    let turns: Vec<_> = standing
        .filter(|one| named.contains(&one.turn))
        .map(|one| one.turn as i64)
        .collect();
    Ok(files.redact_turns(id, None, Some(&turns), who(by))?)
}

impl Turns<'_> {
    fn part(&self, files: &FileStore, id: &str, part: &Part, by: &str) -> Result<Done> {
        let records = part.records.iter().map(TurnRecord::from_json);
        let records: std::result::Result<Vec<_>, _> = records.collect();
        let write = Write {
            draft: part.draft.clone(),
            records: records
                .map_err(|_| Stop::Wrong)?
                .into_iter()
                .map(|(_, record)| record)
                .collect(),
            turn_bytes: part.turn_bytes,
            seal: part.seal,
            discard: part.discard,
            actor: None,
            stamp: who(by).map(str::to_string),
        };
        match files.write_records(id, write, &LIMITS) {
            Err(error @ (TurnError::Io(_) | TurnError::Memory(_))) => Err(error.into()),
            // A refusal changes nothing, here and on every other computer.
            answer => Ok(Done::Part(answer)),
        }
    }
}

impl Files for Turns<'_> {
    type Change = HistoryChange;
    type Made = Done;

    fn read(&self) -> Result<Option<String>> {
        match std::fs::read_to_string(&self.read) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(StoreError::Io(error).into()),
        }
    }

    fn apply(&self, said: &Said<HistoryChange>, read: &Read) -> Result<Done> {
        let files = self.files.doing(Doing::Again(Applied {
            at: said.at,
            read: None,
            text: None,
        }));
        let done = match &said.change {
            HistoryChange::Part { conversation, part } => {
                if said.erased {
                    // This computer may have read the beginning before it was erased.
                    let draft = part.draft.clone();
                    let gone = Part {
                        draft,
                        discard: true,
                        ..Part::default()
                    };
                    self.part(&files, conversation, &gone, &said.by)?;
                }
                self.part(&files, conversation, part, &said.by)?
            }
            HistoryChange::Gone { .. } => Done::Nothing,
            HistoryChange::Erase {
                conversation,
                turns,
            } => Done::Erased(erase(&files, conversation, turns.as_deref(), &said.by)?),
        };
        let folder = self.read.parent().expect("a file in a folder");
        private_mkdir(folder).map_err(StoreError::Io)?;
        atomic_write(&self.read, &read.text(), true).map_err(StoreError::Io)?;
        Ok(done)
    }
}

impl History<'_> {
    /// One part of a turn, on the host and here. The answers are the file store's own.
    pub fn write(&self, id: &str, write: Write) -> Result<Written> {
        write.check().map_err(TurnError::Value)?;
        let held = self.hold()?;
        let by = write.opening_actor().unwrap_or_default();
        let is_question = write.records.is_empty() && !write.seal && !write.discard;
        let part = |records: &[TurnRecord], is_last: bool| Part {
            draft: write.draft.clone(),
            records: records.iter().map(|one| one.to_json(None)).collect(),
            turn_bytes: write.turn_bytes,
            seal: write.seal && is_last,
            discard: write.discard,
        };
        let pieces: Vec<_> = {
            let cuts = cuts(&write.records);
            let last = cuts.len() - 1;
            let pieces = cuts.into_iter().enumerate();
            pieces
                .map(|(at, one)| part(&write.records[one], at == last))
                .collect()
        };
        self.catch_up(&held, "")?;
        let asked = match is_question {
            true => self.files.files.doing(Doing::Now),
            false => self.files.files.doing(Doing::Rehearsed),
        };
        let mut answer = asked.write_records(id, write, &LIMITS)?;
        if is_question {
            return Ok(answer);
        }
        let (mut stored, mut freed) = (0, 0);
        for part in pieces {
            let change = HistoryChange::Part {
                conversation: id.into(),
                part,
            };
            let done = self.add(&held, false, &mut |_| Ok(Some(wanted(change.clone(), &by))))?;
            if let Some(Done::Part(made)) = done {
                answer = made?;
                stored += answer.stored_bytes;
                freed += answer.freed_bytes;
            }
        }
        (answer.stored_bytes, answer.freed_bytes) = (stored, freed);
        Ok(answer)
    }

    /// Take the text of these turns, or of the whole conversation, out of the log and of
    /// the files on every computer. The answer is how many turns there were.
    pub fn erase(
        &self,
        id: &str,
        through: Option<i64>,
        turns: Option<&[i64]>,
        by: Option<&str>,
    ) -> Result<usize> {
        let (through, named) = selection(through, turns)?;
        let is_whole = through.is_none() && named.is_none();
        let held = self.hold()?;
        let (mut walk, mut is_last) = (Walk::default(), false);
        loop {
            let done = self.add(&held, true, &mut |at| {
                // The files are as the log says at this place.
                let mut standing = self.files.files.standing_turns(id)?;
                standing.retain(|one| match &named {
                    Some(named) => named.contains(&one.turn),
                    None => through.is_none_or(|through| one.turn <= through),
                });
                self.walk(&mut walk, at, id, is_whole, &standing)?;
                if standing.is_empty() && walk.found.is_empty() {
                    return Ok(None);
                }
                // The turns are named with the last texts. Stopped before, it is done again.
                is_last = walk.found.len() <= INSTEAD;
                let numbers = standing.iter().map(|one| one.turn);
                let change = HistoryChange::Erase {
                    conversation: id.into(),
                    turns: match is_last {
                        true => (!is_whole).then(|| numbers.collect()),
                        false => Some(vec![]),
                    },
                };
                let first = walk.found.iter().take(INSTEAD);
                Ok(Some(Wanted {
                    instead: first.cloned().collect(),
                    ..wanted(change, by.unwrap_or_default())
                }))
            })?;
            match done {
                Some(Done::Erased(count)) if is_last => return Ok(count),
                None => return Ok(0),
                _ => drop(walk.found.drain(..INSTEAD)),
            }
        }
    }

    /// Go on through the log until `until`, and find the entries that have a text of the
    /// turns in `standing`, or of anything in the conversation.
    fn walk(
        &self,
        walk: &mut Walk,
        until: &At,
        id: &str,
        is_whole: bool,
        standing: &[RecordHeader],
    ) -> Result<()> {
        let (Walk { at, found }, log) = (walk, self.log());
        if at.number == until.number {
            return Ok(());
        }
        self.each(at, &mut |at, given| {
            let mut said: Said<HistoryChange> = log.next(at, given, |number| self.key(number))?;
            let goes_on = at.number < until.number;
            let HistoryChange::Part { conversation, part } = &said.change else {
                return Ok(goes_on);
            };
            let turn = standing.iter().find(|one| one.draft == part.draft);
            let is_lost = conversation == id && (is_whole || turn.is_some());
            if !is_lost || said.erased || part.discard {
                return Ok(goes_on);
            }
            let end = turn.filter(|_| part.seal);
            if let Some(end) = end {
                said.by = end.actor.clone().unwrap_or_default();
            }
            said.change.forget(end.is_some());
            said.erased = true;
            let number = key_number(&given.body).map_err(|_| Error::from(Stop::Wrong))?;
            let key = self.key(number).ok_or(Stop::Key(number))?;
            let place = log.place(&given.id, given.number);
            found.push((given.number, close(&key, number, &place, &said.text())));
            Ok(goes_on)
        })
    }
}

/// How far the log was searched for what is erased, and what was found.
#[derive(Default)]
struct Walk {
    at: At,
    /// Entries as they are without their text.
    found: Vec<(u64, Vec<u8>)>,
}

fn wanted(change: HistoryChange, by: &str) -> Wanted<HistoryChange> {
    Wanted {
        said: Said {
            at: Stamp::now(),
            by: by.into(),
            before: None,
            erased: false,
            change,
        },
        instead: vec![],
    }
}

/// Runs of records, each small enough for one entry. One run where there are none.
fn cuts(records: &[TurnRecord]) -> Vec<Range<usize>> {
    let (mut cuts, mut from, mut size) = (vec![], 0, 0);
    for (at, record) in records.iter().enumerate() {
        if size > 0 && size + record.text.len() > PART_BYTES {
            cuts.push(from..at);
            (from, size) = (at, 0);
        }
        size += record.text.len();
    }
    cuts.push(from..records.len());
    cuts
}
