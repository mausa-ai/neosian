//! What one call of a store's search indexer did, and how much it may read.

use serde::Serialize;

/// Text one call reads when it names no `bytes`.
pub const BYTES: u64 = 8 << 20;
const LEAST: u64 = 1 << 10;
const MOST: u64 = 64 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Indexed {
    /// Turns whose last record was indexed.
    pub turns: u64,
    pub records: u64,
    /// Text read, in bytes.
    pub bytes: u64,
    /// Whether turns are still waiting.
    pub more: bool,
}

impl Indexed {
    pub fn check(bytes: u64) -> Result<(), String> {
        if (LEAST..=MOST).contains(&bytes) {
            return Ok(());
        }
        Err(format!("bytes must be between {LEAST} and {MOST}"))
    }
}
