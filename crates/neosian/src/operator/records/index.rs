//! `neosian records index` (DESIGN §40.55): steps of the search indexer until
//! no turn waits. It resumes where it stopped, so it can be interrupted and
//! run beside another one, and beside the servers.

use std::io::{self, Write};

use crate::conversation::Error;
use crate::conversation::turn_records::INDEX_BYTES;
use crate::state::records::{Fault, Records, Source};

pub(super) fn run(source: &Source, out: &mut impl Write) -> Result<(), Error> {
    let Some(keeper) = source.keeper()? else {
        return Err(source.absent());
    };
    loop {
        let step = keeper.index(INDEX_BYTES).map_err(Fault::into_error)?;
        serde_json::to_writer(&mut *out, &step).map_err(io::Error::from)?;
        writeln!(out)?;
        out.flush()?;
        if !step.more {
            return Ok(());
        }
        // A step that read nothing would repeat for ever.
        if step.records == 0 {
            return Err(Error::Value(
                "the indexer read nothing; nothing more was asked".into(),
            ));
        }
    }
}
