//! The inbox (`messaging/core.py`, DESIGN §34): the message documents of
//! the scopes a reader reaches, each held to its address, the lineage a
//! session is addressed through, and the listings. Session identity is
//! never guessed. The writes (`send`, `update`, the lineage note) are in
//! `writes.rs`.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::repeat::current;
use super::types::{InboxMessage, PREFIX, decode, encode, message_path};
use crate::conversation::Error;
use crate::conversation::ids::parse_conversation_id;
use crate::conversation::sessions::{continues, sessions_path};
use crate::memory::{index, mounts::Mount};
use crate::state::{State, several};
use crate::store::error::MemoryError;
use crate::store::grammar::Actor;
use crate::store::time::Stamp;

/// `Mailbox.list`'s page, and the ceiling it refuses above.
pub const LIST_LIMIT: usize = 50;
const LIST_MAX: usize = 500;
const DEFAULT_ACTOR: &str = "mailbox:local";

/// Which messages a listing answers with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListStatus {
    Unread,
    Open,
    Scheduled,
    Closed,
    All,
    /// Every open one, due or not: what the command shows a person.
    Waiting,
}

impl ListStatus {
    pub const ALL: [Self; 5] = [
        Self::Unread,
        Self::Open,
        Self::Scheduled,
        Self::Closed,
        Self::All,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unread => "unread",
            Self::Open => "open",
            Self::Scheduled => "scheduled",
            Self::Closed => "closed",
            Self::All => "all",
            Self::Waiting => "waiting",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut known = Self::ALL.into_iter().chain([Self::Waiting]);
        known.find(|status| status.as_str() == text)
    }
}

#[derive(Debug)]
pub struct Receipt {
    pub message: InboxMessage,
    pub version: u64,
}

/// One scope a mailbox reaches, with the policy of the mount that gave it.
#[derive(Clone)]
pub(super) struct Reach {
    pub scope: String,
    pub path: String,
    pub read_only: bool,
    pub edit_only: bool,
}

impl Reach {
    /// The mount's name, or the scope where there is no mount.
    fn name(&self) -> &str {
        if self.path.is_empty() {
            &self.scope
        } else {
            &self.path
        }
    }
}

/// The scope and ID of messages, and a sentence for each scope that refused.
type Named = (Vec<(String, String)>, Vec<String>);

/// What a listing found.
#[derive(Default)]
pub struct Found {
    pub receipts: Vec<Receipt>,
    /// How many there are, where `receipts` holds the first of them.
    pub total: usize,
    /// One sentence for each scope that refused while others answered.
    pub missed: Vec<String>,
}

impl Found {
    fn whole(self) -> Result<Vec<Receipt>, Error> {
        if self.missed.is_empty() {
            return Ok(self.receipts);
        }
        Err(Error::Value(self.missed.join("; ")))
    }
}

/// An explicitly scoped mailbox; session identity is never guessed.
pub struct Mailbox<'a> {
    pub(super) store: &'a dyn State,
    pub(super) reach: Vec<Reach>,
    pub(super) session: Option<String>,
    pub(super) actor: Actor,
    /// What this caller writes cannot come from a contact: it may start a turn.
    pub(super) checked: bool,
    clock: Option<Stamp>,
}

/// A version of a message that was read, and its document while it is open: a
/// closed one never opens again.
pub type Seen = (u64, Option<String>);

impl<'a> Mailbox<'a> {
    fn new(store: &'a dyn State, reach: Vec<Reach>, session: Option<&str>) -> Self {
        Self {
            store,
            reach,
            session: session.map(str::to_string),
            actor: Actor::parse(DEFAULT_ACTOR).expect("the default actor is grammatical"),
            checked: false,
            clock: None,
        }
    }

    /// Over the mounts' scopes, each once, in mount order: a hook's reach.
    pub fn of_mounts(store: &'a dyn State, mounts: &[Mount], session: Option<&str>) -> Self {
        let mut reach: Vec<Reach> = Vec::new();
        for mount in mounts {
            if !reach.iter().any(|known| known.scope == mount.scope) {
                reach.push(Reach {
                    scope: mount.scope.clone(),
                    path: mount.path.clone(),
                    read_only: mount.read_only,
                    edit_only: mount.edit_only,
                });
            }
        }
        Self::new(store, reach, session)
    }

    /// Over every scope the store holds: the search verb's reach, reads alone.
    pub fn over_scopes(store: &'a dyn State, scopes: Vec<String>) -> Self {
        let reach = scopes
            .into_iter()
            .map(|scope| Reach {
                scope,
                path: String::new(),
                read_only: true,
                edit_only: false,
            })
            .collect();
        Self::new(store, reach, None)
    }

    /// Who the writes are recorded by.
    pub fn with_actor(mut self, actor: Actor) -> Self {
        self.actor = actor;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// A fixed clock (the tests'); the wall clock otherwise, read per call.
    #[cfg(test)]
    pub fn at(mut self, now: Stamp) -> Self {
        self.clock = Some(now);
        self
    }

    pub fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    /// The same reach and clock read as another session.
    pub fn as_session(&self, session: Option<&str>) -> Self {
        Self {
            store: self.store,
            reach: self.reach.clone(),
            session: session.map(str::to_string),
            actor: self.actor.clone(),
            checked: self.checked,
            clock: self.clock,
        }
    }

    pub fn now(&self) -> Stamp {
        self.clock.unwrap_or_else(Stamp::now)
    }

    /// The scope's mount, or the Python side's refusals: not mounted, and
    /// read-only when a write asks.
    pub(super) fn mounted(&self, scope: &str, write: bool) -> Result<&Reach, Error> {
        let Some(reach) = self.reach.iter().find(|reach| reach.scope == scope) else {
            return Err(Error::Value(format!("scope is not mounted: {scope}")));
        };
        if write && reach.read_only {
            return Err(MemoryError::read_only(&reach.path).into());
        }
        Ok(reach)
    }

    /// One message read back and held to its address; absent or redacted
    /// is the document-not-found refusal.
    pub fn view(&self, scope: &str, id: &str) -> Result<Receipt, Error> {
        self.mounted(scope, false)?;
        let path = message_path(id).map_err(Error::Value)?;
        let document = self
            .store
            .read(scope, &path)?
            .filter(|document| !document.envelope.redacted)
            .ok_or_else(|| MemoryError::not_found(scope, &path))?;
        let message = decode(&document.content).map_err(Error::Value)?;
        if message.scope != scope || message_path(&message.id).map_err(Error::Value)? != path {
            let mismatch = "message envelope does not match its storage address";
            return Err(Error::Value(mismatch.to_string()));
        }
        Ok(Receipt {
            message: current(message, self.now()),
            version: document.envelope.version,
        })
    }

    /// Every version of one message, newest first, the redacted skipped.
    pub fn history(&self, scope: &str, id: &str) -> Result<Vec<InboxMessage>, Error> {
        let receipt = self.view(scope, id)?;
        let path = message_path(id).map_err(Error::Value)?;
        let rows = self
            .store
            .versions(scope, &path, receipt.version as usize)?;
        rows.iter()
            .filter(|row| !row.redacted)
            .map(|row| decode(&row.content).map_err(Error::Value))
            .collect()
    }

    /// The scope and ID of every message in `scope`, or in every scope reached, closed
    /// ones included, and a sentence for each scope that refused.
    pub fn named(&self, scope: Option<&str>) -> Result<Named, Error> {
        let one = scope.map(|scope| self.mounted(scope, false)).transpose()?;
        let reach = one.map_or(self.reach.as_slice(), std::slice::from_ref);
        let listed = several::answered(self.store.at_once(), reach, |reach| {
            self.store.list_documents(&reach.scope, PREFIX)
        })?;
        let (mut named, mut missed) = (Vec::new(), Vec::new());
        for (reach, entries) in reach.iter().zip(listed) {
            match entries {
                Ok(entries) => named.extend(
                    entries
                        .into_iter()
                        .filter(|entry| !entry.redacted)
                        .map(|entry| (reach.scope.clone(), entry.path[PREFIX.len()..].to_owned())),
                ),
                Err(error) => missed.push(index::missed(reach.name(), error)),
            }
        }
        Ok((named, missed))
    }

    /// `reached`, for a caller that has no way to say what is missing.
    pub fn all(&self, scope: Option<&str>) -> Result<Vec<Receipt>, Error> {
        self.reached(scope)?.whole()
    }

    /// Every live message of one scope, or of every scope reached, by
    /// creation then id; one deleted between the listing and its read is
    /// skipped. A scope that refused while others answered is named instead.
    pub fn reached(&self, scope: Option<&str>) -> Result<Found, Error> {
        let (named, missed) = self.named(scope)?;
        let read = several::each(self.store.at_once(), &named, |(scope, id)| {
            match self.view(scope, id) {
                Err(Error::Memory(error)) if error.code == "memory_document_not_found" => Ok(None),
                read => read.map(Some),
            }
        })?;
        let mut found: Vec<Receipt> = read.into_iter().flatten().collect();
        found.sort_by(|a, b| {
            (a.message.created_at.instant(), &a.message.id)
                .cmp(&(b.message.created_at.instant(), &b.message.id))
        });
        Ok(Found {
            total: found.len(),
            receipts: found,
            missed,
        })
    }

    /// Every open message this session may read, due or not, the earliest due
    /// first. `seen` keeps what was read before, so that a version is read once.
    pub fn open(&self, seen: &mut BTreeMap<String, Seen>) -> Result<Vec<InboxMessage>, Error> {
        let (mut found, mut known) = (Vec::new(), BTreeMap::new());
        for reach in &self.reach {
            let mut lineage: Option<HashSet<String>> = None;
            for entry in self.store.list_documents(&reach.scope, PREFIX)? {
                if entry.redacted {
                    continue;
                }
                let address = format!("{}/{}", reach.scope, entry.path);
                let before = seen.get(&address).filter(|(at, _)| *at == entry.version);
                let one = match before {
                    Some(before) => before.clone(),
                    None => match self.view(&reach.scope, &entry.path[PREFIX.len()..]) {
                        Err(Error::Memory(error)) if error.code == "memory_document_not_found" => {
                            continue;
                        }
                        read => {
                            let read = read?;
                            let open = read.message.status == "open";
                            (read.version, open.then(|| encode(&read.message)))
                        }
                    },
                };
                let open = one.1.as_deref().map(decode).transpose();
                known.insert(address, one.clone());
                let Some(message) = open.map_err(Error::Value)? else {
                    continue;
                };
                let message = current(message, self.now());
                if let Some(conversation) = &message.conversation {
                    if lineage.is_none() {
                        lineage = Some(self.lineage(&reach.scope)?);
                    }
                    if !lineage.iter().any(|all| all.contains(conversation)) {
                        continue;
                    }
                }
                found.push(message);
            }
        }
        // Another workspace's stay known; one that is gone here is forgotten.
        let here = |address: &String| {
            self.reach
                .iter()
                .any(|reach| address.starts_with(&format!("{}/{PREFIX}", reach.scope)))
        };
        seen.retain(|address, _| !here(address));
        seen.extend(known);
        found.sort_by_key(|item| (item.due_at.instant(), item.created_at.instant()));
        Ok(found)
    }

    /// The sessions this one succeeds, itself included: every `continues`
    /// line of a sessions document and every immediate `message-links/`
    /// declaration, which can precede the recorder's Stop.
    pub fn lineage(&self, scope: &str) -> Result<HashSet<String>, Error> {
        self.mounted(scope, false)?;
        let mut pending: Vec<String> = self.session.iter().cloned().collect();
        let mut found = HashSet::new();
        while let Some(current) = pending.pop() {
            if !found.insert(current.clone()) {
                continue;
            }
            if let Some(document) = self.store.read(scope, &sessions_path(&current))?
                && !document.envelope.redacted
            {
                for parent in continues(&document.content) {
                    parse_conversation_id(&parent)?;
                    pending.push(parent);
                }
            }
            let prefix = format!("message-links/{current}/");
            for entry in self.store.list_documents(scope, &prefix)? {
                if !entry.redacted {
                    let parent = entry.path[prefix.len()..].to_string();
                    parse_conversation_id(&parent)?;
                    pending.push(parent);
                }
            }
        }
        Ok(found)
    }

    /// `listed`, for a caller that has no way to say what is missing.
    pub fn list(
        &self,
        scope: Option<&str>,
        status: ListStatus,
        limit: usize,
        addressed: bool,
        wake_only: bool,
    ) -> Result<Vec<Receipt>, Error> {
        self.listed(scope, status, limit, addressed, wake_only, None)?
            .whole()
    }

    /// The messages a listing answers with, the earliest due first, at
    /// most `limit`: an addressed message only through lineage, and under
    /// `wake_only` the wake deliveries still pending. `text` has to be in the
    /// body, in any case of letters. With them, the scopes that refused.
    pub fn listed(
        &self,
        scope: Option<&str>,
        status: ListStatus,
        limit: usize,
        addressed: bool,
        wake_only: bool,
        text: Option<&str>,
    ) -> Result<Found, Error> {
        if !(1..=LIST_MAX).contains(&limit) {
            return Err(Error::Value("limit must be between 1 and 500".to_string()));
        }
        let now = self.now();
        let text = text.map(str::to_lowercase);
        let mut lineage: HashMap<String, HashSet<String>> = HashMap::new();
        let mut found = Vec::new();
        let Found {
            receipts, missed, ..
        } = self.reached(scope)?;
        for receipt in receipts {
            let item = &receipt.message;
            if wake_only
                && (!item.may_wake()
                    || !item.unread(now)
                    || item.claimed(now)
                    || item
                        .wake_until
                        .is_some_and(|until| until.instant() > now.instant()))
            {
                continue;
            }
            if addressed && let Some(conversation) = &item.conversation {
                if !lineage.contains_key(&item.scope) {
                    let reach = self.lineage(&item.scope)?;
                    lineage.insert(item.scope.clone(), reach);
                }
                if !lineage[&item.scope].contains(conversation) {
                    continue;
                }
            }
            let matches = match status {
                ListStatus::All => true,
                ListStatus::Unread => item.unread(now),
                ListStatus::Open => item.available(now),
                ListStatus::Scheduled => {
                    item.status == "open" && item.due_at.instant() > now.instant()
                }
                ListStatus::Closed => item.status != "open",
                ListStatus::Waiting => item.status == "open",
            };
            let said = |text: &String| item.body.to_lowercase().contains(text);
            if matches && text.as_ref().is_none_or(said) {
                found.push(receipt);
            }
        }
        found.sort_by_key(|receipt| {
            let item = &receipt.message;
            (
                item.due_at.instant(),
                item.created_at.instant(),
                item.id.clone(),
            )
        });
        let total = found.len();
        found.truncate(limit);
        Ok(Found {
            receipts: found,
            total,
            missed,
        })
    }
}
