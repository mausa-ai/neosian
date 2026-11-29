//! Client readers (A1): a native session's hooks, and the client's own files
//! where its hooks do not carry a turn whole, as the recorder's events.

pub mod agy;
pub mod agy_window;
mod bounded;
mod stage;
pub mod vibe;
mod vibe_journal;

use crate::conversation::Error;
use crate::profile::model::Capture;
use crate::record::land::Landed;
use crate::record::payload::Payload;
use crate::record::settings::Settings;
use crate::record::spool::Spool;
use crate::store::grammar::Actor;
use std::io::Write;

/// Whether a client reader files this agent's hook calls.
pub fn reads(agent: &str) -> bool {
    matches!(agent, "agy" | "vibe")
}

/// One hook call of a client with a reader, under the session lock, after
/// consent and pause (the span's id, the writer, the event and the payload).
pub fn land(
    settings: &Settings,
    spool: &Spool,
    call: (&str, &Actor, &str, &Payload),
    policy: Option<&Capture>,
    err: &mut dyn Write,
) -> Result<Landed, Error> {
    if settings.agent == "vibe" {
        vibe::land(settings, spool, call, policy, err)
    } else {
        agy::land(settings, spool, call, policy, err)
    }
}
