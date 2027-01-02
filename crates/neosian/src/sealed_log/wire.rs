//! The logs at the host, as a signed-in computer asks for them.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};

use super::chain::Given;
use super::entry::Kind;
use super::follow::Keys;
use super::keeper::{Added, Adding, Keeper, Kept, News};
use super::store::{Person, SealedStore, index_keys};
use super::words::say;
use crate::chat::crypto::{b64, unb64};
use crate::chat::host::{Fail, Host, Result};
use crate::chat::machine;
use crate::login::local::{MachineCredential, State};
use crate::store::error::MemoryError;

/// The most seconds that one request takes: a whole answer has several megabytes.
const SECONDS: u64 = 60;

type StoreResult<T> = std::result::Result<T, crate::store::error::Error>;

/// The person went back to Standard, and there are no logs any more.
pub const OVER: &str = "no_full_encryption";

pub struct SignedIn {
    credential: MachineCredential,
    host: Host,
}

impl SignedIn {
    pub fn new(credential: MachineCredential, logs: &str) -> Result<Self> {
        let host = Host::new(logs, String::new(), SECONDS)?;
        Ok(Self { credential, host })
    }

    /// The host with the credential of now: an open session outlives a new login.
    fn host(&self) -> Result<Host> {
        Ok(self.host.with(self.credential.token().map_err(Fail::Said)?))
    }

    /// Ask, and have the login read anew if there are no logs any more.
    fn ask<T>(&self, ask: impl FnOnce(Host) -> Result<T>) -> Result<T> {
        let answer = ask(self.host()?);
        if matches!(&answer, Err(fail) if fail.code() == OVER) {
            crate::remote::note_moved(&self.credential.home);
        }
        answer
    }
}

/// Where the files of an account with full encryption lie.
pub fn folder(home: &Path, account: &str) -> PathBuf {
    home.join("sealed").join(account)
}

impl SealedStore {
    /// The store of an account with full encryption: its files lie in the home, one folder
    /// for each account.
    pub fn of_login(login: &State, credential: MachineCredential) -> StoreResult<Self> {
        let logs = login.logs_endpoint.as_deref().unwrap_or_default();
        let account = &login.account.id;
        let computer = login.device.as_ref().map_or("unknown", |one| &one.id);
        let home = folder(&credential.home, account);
        let host = SignedIn::new(credential, logs)
            .map_err(|fail| MemoryError::configuration(fail.text()))?;
        Ok(Self::new(home, account, computer, Box::new(host)))
    }
}

impl Person for SignedIn {
    fn index_keys(&self) -> Result<Keys> {
        let home = &self.credential.home;
        let machine = machine::signed_in(home, SECONDS)?;
        Ok(index_keys(&machine.keyring(home)?))
    }

    fn go_on(&self) {
        super::fetch::spawn(&self.credential.home);
    }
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
    Fail::Said(say("answer"))
}

impl Keeper for SignedIn {
    fn logs(&self) -> Result<Vec<Kept>> {
        self.ask(|host| host.get(""))
    }

    fn make(&self, log: &str, kind: Kind) -> Result<()> {
        let new = json!({"id": log, "kind": kind.as_str()});
        self.ask(|host| host.post::<Value>("", &new)).map(drop)
    }

    fn remove(&self, log: &str) -> Result<()> {
        match self.ask(|host| host.delete(log)) {
            Err(fail) if fail.code() == "log_not_found" => Ok(()),
            answer => answer,
        }
    }

    fn news(&self, log: &str, after: u64) -> Result<News> {
        let question = json!({"logs": [{"id": log, "after": after}]});
        let mut all: Vec<NewsAnswer> = self.ask(|host| host.post("news", &question))?;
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
        let Adding {
            after, generation, ..
        } = adding;
        let mut body = json!({"after": after, "generation": generation, "entries": entries});
        if !adding.instead.is_empty() {
            let instead = adding.instead.iter();
            body["instead"] = instead
                .map(|(number, body)| json!({"number": number, "body": b64(body)}))
                .collect();
        }
        if !adding.reminders.is_empty() {
            body["reminders"] = json!(adding.reminders);
        }
        let path = format!("{log}/entries");
        match self.ask(|host| host.post::<AddedAnswer>(&path, &body)) {
            Ok(added) => Ok(Added::At(added.first)),
            Err(fail) if ["log_moved", "log_entry_taken"].contains(&fail.code()) => {
                Ok(Added::Moved)
            }
            Err(fail) => Err(fail),
        }
    }
}
