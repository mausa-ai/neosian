//! Whoever keeps the logs: the host, and a stand-in in tests.

use serde::Deserialize;

use super::chain::Given;
use super::dates::Heard;
use super::entry::Kind;
use crate::chat::host::Result;

/// The most bodies that one request replaces. Tests need rounds without a thousand entries.
pub const INSTEAD: usize = if cfg!(test) { 5 } else { 1_000 };

/// The largest body that the host takes.
pub const BODY: usize = 1 << 20;

pub struct New {
    pub id: String,
    pub body: Vec<u8>,
}

/// What came after an entry, or a part of it. `last` is the newest number there is.
pub struct News {
    pub last: u64,
    pub entries: Vec<Given>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Added {
    /// The number of the first one; the others follow it.
    At(u64),
    /// There is something newer, which may be this very entry, sent before.
    Moved,
}

/// What is added at once.
pub struct Adding<'a> {
    /// The newest entry that the writer knows.
    pub after: u64,
    /// That of the person's keys from which the key of these entries comes.
    pub generation: u32,
    pub entries: &'a [New],
    /// Bodies without the text that is erased, for the entries with these numbers.
    pub instead: &'a [(u64, Vec<u8>)],
    /// The reminders that the entries speak of.
    pub reminders: Heard,
}

/// A log that there is.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Kept {
    pub id: String,
    pub kind: String,
}

pub trait Keeper {
    /// The logs of the account.
    fn logs(&self) -> Result<Vec<Kept>>;
    fn make(&self, log: &str, kind: Kind) -> Result<()>;
    /// Delete a log with everything in it. One that is gone already is no fault.
    fn remove(&self, log: &str) -> Result<()>;
    fn news(&self, log: &str, after: u64) -> Result<News>;
    fn add(&self, log: &str, adding: &Adding<'_>) -> Result<Added>;
}
