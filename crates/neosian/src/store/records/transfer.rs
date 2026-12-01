//! Stream the sealed turns of a login snapshot under the store lock.

use super::super::turns::walk_turn_log;
use super::source::open_at;
use crate::conversation::rows::TURNS;
use crate::conversation::rows_header::{RecordHeader, Row};
use crate::conversation::turn_records::{DraftCheck, Header, Refusal, TurnRecord};
use crate::conversation::{Error, Refused, Turn};
use crate::store::FileStore;

pub(crate) enum TransferItem {
    Whole(Turn),
    Header(Header),
    Record(u64, TurnRecord),
}

impl FileStore {
    /// Keep a reproducible encoding for any turn an earlier login can have
    /// staged. A sealed turn past the whole-read budget supplies its original
    /// record stream, with each record verified as it passes.
    pub(crate) fn read_transfer_items(
        &self,
        id: &str,
        visit: &mut dyn FnMut(TransferItem) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let _held = self.lock()?;
        let rows = self.turn_reader(id)?;
        let file = self.conversation_file(id, TURNS)?;
        walk_turn_log(&file, &rows, id, &mut |row| match row {
            Row::Records(sealed) if sealed.bytes > rows.max_turn_bytes => {
                self.transfer_records(id, sealed, visit)
            }
            other => visit(TransferItem::Whole(self.assemble(&rows, id, other)?)),
        })
    }

    fn transfer_records(
        &self,
        id: &str,
        sealed: RecordHeader,
        visit: &mut dyn FnMut(TransferItem) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let RecordHeader {
            turn,
            created_at,
            actor,
            records,
            bytes,
            ..
        } = sealed;
        let path = self.record_file(id, turn)?;
        let mut source = open_at(&path, 0, 0, id, turn)?;
        let invalid = |why: String| Refused::format_unsupported(id, &format!("turn {turn}: {why}"));
        let mismatch = || invalid("its records do not match its header".into());
        visit(TransferItem::Header(Header {
            turn,
            created_at,
            actor,
            redacted: false,
            records,
            bytes,
        }))?;
        let mut check = DraftCheck::default();
        while let Some((record, _)) = source.next(id)? {
            if check.next_seq() >= records {
                return Err(mismatch().into());
            }
            check
                .admit(&record, Some(bytes), bytes)
                .map_err(|why| match why {
                    Refusal::Invalid(why) => invalid(why),
                    _ => mismatch(),
                })?;
            visit(TransferItem::Record(turn, record))?;
        }
        if check.next_seq() != records || check.bytes() != bytes {
            return Err(mismatch().into());
        }
        check.sealable().map_err(invalid)?;
        Ok(())
    }
}
