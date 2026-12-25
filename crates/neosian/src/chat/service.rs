//! The person's chats and contacts. Everything the host answers is opened
//! and checked here before anyone sees it; `reading.rs` pages through a chat
//! and `writing.rs` seals what is sent.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::envelope::{Envelope, Kind};
use super::host::{Fail, Host, Result};
use super::keys::Keyring;
use super::machine;
use super::people::{Listed, Person, one_line};
use super::words::fill;

const TITLE_CHARS: usize = 120;
const AGENT_CHARS: usize = 64;
#[derive(Deserialize)]
pub(super) struct StoredMessage {
    pub(super) seq: u64,
    created_at: String,
    pub(super) envelope: Value,
}

#[derive(Deserialize)]
pub(super) struct StoredChat {
    id: String,
    contact_id: Option<String>,
    last_at: String,
    unread: u64,
    title: StoredMessage,
}

/// One message as it can be shown.
#[derive(Serialize)]
pub struct Message {
    pub seq: u64,
    pub at: String,
    /// Null for the person's own side.
    pub from: Option<String>,
    pub new: bool,
    /// False when it could not be opened or was not written by who the host
    /// says. What it claims to be is then never shown.
    pub verified: bool,
    pub title: bool,
    pub text: Option<String>,
    /// The agent that wrote it, by its own account.
    pub agent: Option<String>,
}

#[derive(Serialize)]
pub struct Chat {
    pub id: String,
    /// The other person's account; null between the person's own agents.
    pub contact: Option<String>,
    pub name: Option<String>,
    /// Null when it cannot be verified; nothing is sent to such a chat.
    pub title: Option<String>,
    pub unread: u64,
    pub last_at: String,
}

#[derive(Deserialize, Serialize)]
pub struct Session {
    pub session: String,
    pub agent: String,
    pub project: Option<String>,
    pub active_at: String,
}

pub struct Chats {
    pub(super) host: Host,
    pub(super) own: Keyring,
    pub people: Vec<Person>,
}

/// Open the chats and do one thing. Keys that changed meanwhile are read
/// again once: a new machine or a contact's new keys are not an error.
pub fn with<T>(home: &Path, act: impl Fn(&Chats) -> Result<T>) -> Result<T> {
    match act(&Chats::open(home)?) {
        Err(fail) if fail.code() == "chat_keys_changed" => act(&Chats::open(home)?),
        done => done,
    }
}

/// A title as it is sent and shown: one plain line.
pub fn title(text: &str) -> String {
    one_line(text, TITLE_CHARS)
}

/// A chat's ID as the host takes it, so that nothing else enters a path.
pub fn chat_id(text: &str) -> Result<String> {
    uuid::Uuid::try_parse(text.trim())
        .map(|id| id.to_string())
        .map_err(|_| Fail::said("bad_chat"))
}

impl Chats {
    pub fn open(home: &Path) -> Result<Self> {
        let machine = machine::signed_in(home, 15)?;
        let own = machine.keyring(home)?;
        Self::of(machine.host, own)
    }

    pub(super) fn of(host: Host, own: Keyring) -> Result<Self> {
        #[derive(Deserialize)]
        struct Contacts {
            contacts: Vec<Listed>,
        }
        let listed: Contacts = host.get("contacts")?;
        let people = listed.contacts.into_iter();
        let people = people.map(|one| Person::read(&own, one)).collect();
        Ok(Self { host, own, people })
    }

    pub fn person(&self, id: &str) -> Option<&Person> {
        self.people.iter().find(|person| person.id == id)
    }

    /// A contact by name or ID, as an agent or a person writes it.
    pub fn find(&self, wanted: &str) -> Result<&Person> {
        let wanted = wanted.trim();
        if let Some(person) = self.person(wanted) {
            return Ok(person);
        }
        let shown = one_line(wanted, 80);
        let named = |person: &&Person| {
            let name = person.name.as_deref().unwrap_or_default();
            !name.is_empty() && name.to_lowercase() == shown.to_lowercase()
        };
        let mut found = self.people.iter().filter(named);
        match (found.next(), found.next()) {
            (Some(person), None) => Ok(person),
            (Some(_), Some(_)) => Err(Fail::Said(fill("many_contacts", &[("name", &shown)]))),
            _ => Err(Fail::Said(fill("bad_contact", &[("name", &shown)]))),
        }
    }

    /// Open one message of `chat`, whose other member is `contact`. The
    /// second value is who it was sealed for, as its writer signed it.
    pub(super) fn opened(
        &self,
        chat: &str,
        contact: Option<&str>,
        stored: &StoredMessage,
    ) -> (Message, Vec<String>) {
        let mut message = Message {
            seq: stored.seq,
            at: stored.created_at.clone(),
            from: None,
            new: false,
            verified: false,
            title: false,
            text: None,
            agent: None,
        };
        let Ok(envelope) = serde_json::from_value::<Envelope>(stored.envelope.clone()) else {
            return (message, Vec::new());
        };
        let mine = envelope.from == self.own.account;
        let sign = if mine {
            self.own.bundle(envelope.generation).map(|one| one.sign)
        } else {
            let sender = contact.filter(|contact| *contact == envelope.from);
            sender
                .and_then(|id| self.person(id))
                .ok_or(super::crypto::Refused)
                .and_then(|person| person.signing(envelope.generation))
        };
        let content = sign.and_then(|sign| envelope.read(&self.own, &sign));
        let Some(content) = content.ok().filter(|_| envelope.chat == chat) else {
            return (message, Vec::new());
        };
        message.from = (!mine).then(|| envelope.from.clone());
        message.verified = true;
        message.title = envelope.kind == Kind::Title;
        message.text = Some(if message.title {
            title(&content.text)
        } else {
            content.text
        });
        message.agent = content
            .agent
            .map(|agent| one_line(&agent, AGENT_CHARS))
            .filter(|agent| !agent.is_empty());
        (message, envelope.members())
    }

    /// A chat with its title. The host says who the other member is; the
    /// signed title has to agree, or a message could be sealed for someone
    /// the person never opened this chat with.
    pub(super) fn shown(&self, stored: StoredChat) -> Chat {
        let contact = stored.contact_id;
        let (title, members) = self.opened(&stored.id, contact.as_deref(), &stored.title);
        let mut expected = vec![self.own.account.clone()];
        expected.extend(contact.clone());
        expected.sort();
        let agreed = title.verified && title.title && members == expected;
        let person = contact.as_deref().and_then(|id| self.person(id));
        Chat {
            id: stored.id,
            name: person.and_then(|person| person.name.clone()),
            contact,
            title: title.text.filter(|text| agreed && !text.is_empty()),
            unread: stored.unread,
            last_at: stored.last_at,
        }
    }

    pub fn list(&self, contact: Option<&str>, limit: usize) -> Result<(Vec<Chat>, bool)> {
        #[derive(Deserialize)]
        struct Listed {
            chats: Vec<StoredChat>,
            next: Option<String>,
        }
        let only = match contact {
            Some(wanted) => format!("&contact_id={}", self.find(wanted)?.id),
            None => String::new(),
        };
        let found: Listed = self.host.get(&format!("chats?limit={limit}{only}"))?;
        let chats = found.chats.into_iter().map(|chat| self.shown(chat));
        Ok((chats.collect(), found.next.is_some()))
    }

    pub fn chat(&self, id: &str) -> Result<Chat> {
        let id = chat_id(id)?;
        let stored: StoredChat = self.host.get(&format!("chats/{id}"))?;
        if stored.id != id {
            return Err(Fail::said("code_chat_not_found"));
        }
        Ok(self.shown(stored))
    }

    pub fn sessions(&self) -> Result<Vec<Session>> {
        #[derive(Deserialize)]
        struct Listening {
            sessions: Vec<Session>,
        }
        let found: Listening = self.host.get("sessions")?;
        Ok(found.sessions)
    }
}
