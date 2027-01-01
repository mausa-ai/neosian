//! Whoever keeps the logs: the host, and a stand-in in tests.

use serde::Deserialize;
use serde_json::json;

use super::chain::Given;
use crate::chat::crypto::{b64, unb64};
use crate::chat::host::{Fail, Host, Result};

/// The most bodies that one request replaces.
pub const INSTEAD: usize = 1_000;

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
    /// Somebody else was first.
    Moved,
}

/// What is added at once.
#[derive(Default)]
pub struct Adding<'a> {
    /// The newest entry that the writer knows, where the order matters.
    pub after: Option<u64>,
    pub entries: &'a [New],
    /// Bodies without the text that is erased, for the entries with these numbers.
    pub instead: &'a [(u64, Vec<u8>)],
}

pub trait Keeper {
    fn news(&self, log: &str, after: u64) -> Result<News>;
    fn add(&self, log: &str, adding: &Adding<'_>) -> Result<Added>;
}

#[derive(Deserialize)]
struct NewsAnswer {
    last: u64,
    entries: Vec<EntryAnswer>,
}

#[derive(Deserialize)]
struct EntryAnswer {
    number: u64,
    id: String,
    hash: String,
    body: String,
}

#[derive(Deserialize)]
struct AddedAnswer {
    first: u64,
}

/// An answer that no host of ours gives.
fn strange() -> Fail {
    Fail::said("sealed_answer")
}

impl Keeper for Host {
    fn news(&self, log: &str, after: u64) -> Result<News> {
        let question = json!({"logs": [{"id": log, "after": after}]});
        let mut all: Vec<NewsAnswer> = self.post("logs/news", &question)?;
        let found = all.pop().ok_or_else(strange)?;
        let given = |one: EntryAnswer| {
            Ok(Given {
                body: unb64(&one.body).map_err(|_| strange())?,
                number: one.number,
                id: one.id,
                hash: one.hash,
            })
        };
        Ok(News {
            last: found.last,
            entries: found
                .entries
                .into_iter()
                .map(given)
                .collect::<Result<_>>()?,
        })
    }

    fn add(&self, log: &str, adding: &Adding<'_>) -> Result<Added> {
        let entries = adding.entries.iter();
        let entries: Vec<_> = entries
            .map(|one| json!({"id": one.id, "body": b64(&one.body)}))
            .collect();
        let mut body = json!({"entries": entries});
        if let Some(after) = adding.after {
            body["after"] = after.into();
        }
        if !adding.instead.is_empty() {
            let instead = adding.instead.iter();
            body["instead"] = instead
                .map(|(number, body)| json!({"number": number, "body": b64(body)}))
                .collect();
        }
        match self.post::<AddedAnswer>(&format!("logs/{log}/entries"), &body) {
            Ok(added) => Ok(Added::At(added.first)),
            Err(fail) if fail.code() == "log_moved" => Ok(Added::Moved),
            Err(fail) => Err(fail),
        }
    }
}
