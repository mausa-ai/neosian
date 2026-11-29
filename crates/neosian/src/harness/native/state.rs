//! The native streams a turn reads with state: Pi's and Cursor's, whose
//! completion depends on what came before (X5a, X5b).

use serde_json::{Map, Value};

use super::{Said, cursor, pi};
use crate::harness::adapter::Agent;

pub enum Reader {
    Pi(pi::Reader),
    Cursor(cursor::Reader),
}

impl Reader {
    /// The stateful reader for `agent`, or None for a stream read line by line.
    pub fn of(agent: Agent) -> Option<Self> {
        match agent {
            Agent::Pi => Some(Self::Pi(pi::Reader::default())),
            Agent::Cursor => Some(Self::Cursor(cursor::Reader::default())),
            _ => None,
        }
    }

    /// What the reader holds of the turn, in bytes (X5d).
    pub fn held(&self) -> u64 {
        match self {
            Self::Pi(reader) => reader.held(),
            Self::Cursor(reader) => reader.held(),
        }
    }

    pub fn line(&mut self, event: &Map<String, Value>) -> Vec<Said> {
        match self {
            Self::Pi(reader) => reader.line(event),
            Self::Cursor(reader) => reader.line(event),
        }
    }
}
