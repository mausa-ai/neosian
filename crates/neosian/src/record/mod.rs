//! `neosian record` (`_foundation/record/`, DESIGN §20.9, §21.7, §33,
//! §40.54 item 17): a foreign agent's hooks write and read the record. One
//! hook payload on stdin per call; `hook_event_name` says which. The prompt
//! and the tool rounds go to the spool; the stop closes the span into the
//! conversation's queue and lands each queued turn as one turn by
//! `<agent>:<session_id>` in the conversation the session id names, with
//! the scope's sessions document; SessionStart prints the memory
//! index, the pending note and "where we left off", which the client
//! injects as context. The mailbox rides along: the inbox on every
//! prompt and tool round, the plugins' poll and delivery events, the
//! lineage note a continue call leaves (#360, R1 slice D).

mod chats;
pub mod cli;
pub mod context;
mod event;
mod fingerprint;
mod generation;
pub(crate) mod held;
mod land;
pub(crate) mod landing;
mod looked;
mod mailbox;
mod output;
mod pause;
pub(crate) mod payload;
pub(crate) mod profile;
pub mod readers;
pub(crate) mod retry;
mod settings;
mod spool;
// Only the Unix-only `harness-file` verb hands a watched event over.
#[cfg_attr(not(unix), allow(dead_code))]
pub mod watched;

/// Whether a profile spool holds closed turns that have not landed (logout).
pub(crate) use landing::queue::waiting;
