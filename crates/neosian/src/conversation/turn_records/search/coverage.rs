//! What a partial record search reached (`partial`, record search version 1).

use serde_json::{Value, json};

use super::RecordHit;
use crate::store::time::Stamp;

/// What an answer leaves out. Nothing, and it is the whole answer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    /// Words that chose no record, being too short or in too many records of
    /// a large history: they neither matched nor scored.
    pub skipped: Vec<String>,
    /// The oldest turn read when the search stopped before the first one.
    pub since: Option<Stamp>,
    /// Turns in scope neither indexed nor read.
    pub unindexed: u64,
}

impl Coverage {
    pub fn complete(&self) -> bool {
        *self == Self::default()
    }

    pub fn to_json(&self) -> Value {
        json!({
            "complete": self.complete(),
            "skipped": self.skipped,
            "since": self.since.map(|at| at.z()),
            "unindexed": self.unindexed,
        })
    }
}

/// A record search's answer, with its coverage when `partial` was asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordAnswer {
    pub hits: Vec<RecordHit>,
    pub coverage: Option<Coverage>,
}

impl From<Vec<RecordHit>> for RecordAnswer {
    fn from(hits: Vec<RecordHit>) -> Self {
        Self {
            hits,
            coverage: None,
        }
    }
}
