//! The conversations of one project, in files here and as a log on the host (DESIGN
//! §40.60). Parts of turns come in from several computers at once. The log has one order,
//! so every computer gives the turns the same numbers.

use std::cmp::Reverse;
use std::path::PathBuf;

use super::chain::{At, Stop};
use super::entry::{close, key_number};
use super::follow::{Error, Files, Follow, Read, Result, Wanted, sign_in};
use super::keeper::INSTEAD;
use super::said::{HistoryChange, Part, Said};
use crate::conversation::Error as TurnError;
use crate::conversation::turn_records::{TurnRecord, Write, Written};
use crate::limits::Records;
use crate::store::erasure::{TurnMark, selection};
use crate::store::error::Error as StoreError;
use crate::store::fileio::{atomic_write, private_mkdir};
use crate::store::time::Stamp;
use crate::store::{Applied, Doing, FileStore};

/// The same on every computer: one that took less would have other turns than the rest.
pub const LIMITS: Records = Records {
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
    Part(Written),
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
    let standing = files.turn_marks(id)?.into_iter();
    let turns: Vec<_> = standing
        .filter(|one| one.draft.is_some() && named.contains(&one.turn))
        .map(|one| one.turn as i64)
        .collect();
    Ok(files.redact_turns(id, None, Some(&turns), who(by))?)
}

impl Turns<'_> {
    /// None if the files refuse it.
    fn part(&self, files: &FileStore, id: &str, part: &Part, by: &str) -> Result<Option<Written>> {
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
            Ok(written) => Ok(Some(written)),
            Err(error @ (TurnError::Io(_) | TurnError::Memory(_))) => Err(error.into()),
            Err(_) => Ok(None),
        }
    }

    /// The end of a turn that was erased, where this computer may have read a part of it
    /// before, or all of it.
    fn end_of_erased(
        &self,
        files: &FileStore,
        id: &str,
        end: &Part,
        by: &str,
    ) -> Result<Option<Written>> {
        let only = |discard| Part {
            draft: end.draft.clone(),
            discard,
            ..Part::default()
        };
        self.part(files, id, &only(true), by)?;
        match self.part(files, id, end, by)? {
            None => self.part(files, id, &only(false), by),
            made => Ok(made),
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
            HistoryChange::Part {
                conversation,
                part,
                turn,
            } => {
                let made = match said.erased {
                    true => self.end_of_erased(&files, conversation, part, &said.by)?,
                    false => self.part(&files, conversation, part, &said.by)?,
                };
                // Whoever wrote it rehearsed it, with the same files. A refusal or another
                // turn says that the files here are not the same.
                let made = made.ok_or(Stop::Wrong)?;
                if made.turn.as_ref().map(|one| one.turn) != *turn {
                    return Err(Stop::Wrong.into());
                }
                Done::Part(made)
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

    fn sign(&self) -> Option<PathBuf> {
        Some(sign_in(self.files))
    }
}

impl History<'_> {
    /// One part of a turn, on the host and here. The answers are the file store's own. What
    /// is there already is not added again.
    pub fn write(&self, id: &str, write: Write) -> Result<Written> {
        write.check().map_err(TurnError::Value)?;
        let held = self.current(None)?;
        let rehearse = |write: &Write, at| {
            let files = self.files.files.doing(Doing::Rehearsed(at));
            files.write_records(id, write.clone(), &LIMITS)
        };
        let by = write.opening_actor().unwrap_or_default();
        let pieces = pieces(&write);
        // Either all of it gets in or nothing.
        let mut answer = rehearse(&write, Stamp::now())?;
        let (mut stored, mut freed) = (0, 0);
        for piece in &pieces {
            let done = self.add(&held, &mut |_| {
                let at = Stamp::now();
                answer = rehearse(piece, at)?;
                if answer.stored_bytes + answer.freed_bytes == 0 {
                    return Ok(None);
                }
                let change = HistoryChange::Part {
                    conversation: id.into(),
                    part: part(piece),
                    turn: answer.turn.as_ref().map(|one| one.turn),
                };
                Ok(Some(wanted(at, &by, change)))
            })?;
            if let Some(Done::Part(made)) = done {
                stored += made.stored_bytes;
                freed += made.freed_bytes;
                answer = made;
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
        let held = self.current(None)?;
        let is_one = |one: &TurnMark| match &named {
            Some(named) => named.contains(&one.turn),
            None => through.is_none_or(|through| one.turn <= through),
        };
        // A turn that ends while this goes on is not one of them.
        let turns = match (through, &named) {
            (None, None) => None,
            _ => {
                let marks = self.files.files.turn_marks(id)?.into_iter();
                let standing = marks.filter(|one| one.draft.is_some() && is_one(one));
                Some(standing.map(|one| one.turn).collect())
            }
        };
        let mut search = Search {
            id,
            turns,
            at: At::default(),
            found: vec![],
        };
        let mut count = None;
        loop {
            let mut sent = 0;
            let done = self.add(&held, &mut |at| {
                // The files are as the log says at this place.
                let marks = self.files.files.turn_marks(id)?;
                self.search(&mut search, at, &marks)?;
                let is_there = |one: &TurnMark| one.draft.is_some() && search.is_named(one.turn);
                if search.found.is_empty() && !marks.iter().any(is_there) {
                    return Ok(None);
                }
                let change = HistoryChange::Erase {
                    conversation: id.into(),
                    turns: search.turns.clone(),
                };
                let first = search.first();
                sent = first.len();
                let instead = first.iter().map(|one| (one.number, one.body.clone()));
                Ok(Some(Wanted {
                    instead: instead.collect(),
                    ..wanted(Stamp::now(), by.unwrap_or_default(), change)
                }))
            })?;
            if let Some(Done::Erased(made)) = done {
                count.get_or_insert(made);
            }
            // The first entry erased them everywhere. Any more only take out of the log what
            // no computer has in its files.
            search.turns = Some(vec![]);
            search.found.drain(..sent);
            if search.found.is_empty() {
                return Ok(count.unwrap_or_default());
            }
        }
    }

    /// Go on through the log until `until`, where the turns are `marks`, and find what has
    /// to lose its text.
    fn search(&self, search: &mut Search<'_>, until: &At, marks: &[TurnMark]) -> Result<()> {
        let mut at = search.at.clone();
        if at.number == until.number {
            return Ok(());
        }
        let open = self.files.files.open_drafts(search.id)?;
        let log = self.log();
        self.each(&mut at, &mut |at, given| {
            let mut said: Said<HistoryChange> =
                log.next(at, given, |number| self.keys.get(number))?;
            let goes_on = at.number < until.number;
            let HistoryChange::Part {
                conversation,
                part,
                turn,
            } = &said.change
            else {
                return Ok(goes_on);
            };
            if conversation != search.id || said.erased || part.discard {
                return Ok(goes_on);
            }
            let made = marks
                .iter()
                .find(|one| one.draft.as_ref() == Some(&part.draft));
            // What is neither a turn nor becomes one was erased or given up before, and
            // nobody has it any more.
            let stays = match made {
                Some(made) => !search.is_named(made.turn),
                None => search.turns.is_some() && open.contains(&part.draft),
            };
            if stays {
                return Ok(goes_on);
            }
            let end = marks.iter().find(|one| Some(one.turn) == *turn);
            if let Some(end) = end {
                // That there was a turn stays, and who wrote it.
                said.by = end.actor.clone().unwrap_or_default();
            }
            said.change.forget(end.is_some());
            said.erased = true;
            let number = key_number(&given.body).map_err(|_| Error::from(Stop::Wrong))?;
            let key = self.keys.get(number).ok_or(Stop::Key(number))?;
            let place = log.place(&given.id, given.number);
            search.found.push(Found {
                number: given.number,
                is_end: end.is_some(),
                body: close(&key, number, &place, &said.text()),
            });
            Ok(goes_on)
        })?;
        search.at = at;
        Ok(())
    }
}

/// What is erased, how far the log was searched for it, and what was found.
struct Search<'a> {
    id: &'a str,
    /// None is the whole conversation.
    turns: Option<Vec<u64>>,
    at: At,
    found: Vec<Found>,
}

/// An entry as it is without its text.
struct Found {
    number: u64,
    /// It ends a turn.
    is_end: bool,
    body: Vec<u8>,
}

impl Search<'_> {
    fn is_named(&self, turn: u64) -> bool {
        self.turns.as_ref().is_none_or(|all| all.contains(&turn))
    }

    /// Those that one request takes. It may be the last one for now, and every computer has
    /// to find the same turns all the same. An end that was erased makes one from nothing,
    /// so the ends go first. Then the newest: no part may be missing before another.
    fn first(&mut self) -> &[Found] {
        self.found
            .sort_by_key(|one| (!one.is_end, Reverse(one.number)));
        &self.found[..self.found.len().min(INSTEAD)]
    }
}

fn wanted(at: Stamp, by: &str, change: HistoryChange) -> Wanted<HistoryChange> {
    Wanted {
        said: Said {
            at,
            by: by.into(),
            before: None,
            erased: false,
            change,
        },
        instead: vec![],
    }
}

fn part(write: &Write) -> Part {
    Part {
        draft: write.draft.clone(),
        records: write.records.iter().map(|one| one.to_json(None)).collect(),
        turn_bytes: write.turn_bytes,
        seal: write.seal,
        discard: write.discard,
    }
}

/// The same in pieces that are each small enough for one entry.
fn pieces(write: &Write) -> Vec<Write> {
    let (mut pieces, mut size) = (vec![vec![]], 0);
    for record in &write.records {
        if size > 0 && size + record.text.len() > PART_BYTES {
            pieces.push(vec![]);
            size = 0;
        }
        size += record.text.len();
        pieces
            .last_mut()
            .expect("one at least")
            .push(record.clone());
    }
    let last = pieces.len() - 1;
    let pieces = pieces.into_iter().enumerate();
    pieces
        .map(|(at, records)| Write {
            records,
            seal: write.seal && at == last,
            ..write.clone()
        })
        .collect()
}
