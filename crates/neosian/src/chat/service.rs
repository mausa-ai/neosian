//! The person's chats and contacts. Everything the host answers is opened
//! and checked here before anyone sees it; `reading.rs` pages through a chat
//! and `writing.rs` seals what is sent.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::asking::State;
use super::card::Card;
use super::cards::{self, Own};
use super::envelope::{Envelope, Kind, Tags};
use super::host::{Fail, Host, Result};
use super::keys::Keyring;
use super::machine;
use super::people::{Listed, Person, id, label, one_line};
use super::pictures::Picture;
use super::question::{Answered, Asked};
use super::session::{Me, is_name};
use super::words::fill;

const TITLE_CHARS: usize = 120;
/// How long the host has for an answer.
pub(super) const SECONDS: u64 = 15;

#[derive(Deserialize)]
pub(super) struct StoredMessage {
    pub(super) seq: u64,
    created_at: String,
    /// For this reader: not when it is addressed to another agent.
    #[serde(default)]
    pub(super) unread: bool,
    /// Whether it came from a browser its person is signed in to.
    #[serde(default)]
    by_person: Option<bool>,
    envelope: Value,
}

#[derive(Deserialize)]
#[serde(transparent)]
pub(super) struct Id(#[serde(deserialize_with = "id")] pub(super) String);

#[derive(Deserialize)]
pub(super) struct StoredChat {
    pub(super) id: Id,
    contact_id: Option<Id>,
    last_at: String,
    unread: u64,
    first_unread: Option<u64>,
    title: StoredMessage,
    /// `board`, `session` for the page of one, or `chat` where the host does not say.
    #[serde(default)]
    pub(super) kind: String,
    /// What the person keeps about it, encrypted for them alone.
    #[serde(default)]
    pub(super) note: Option<String>,
    #[serde(default)]
    pub(super) note_version: u64,
    /// The board of a chat, and the chat of a board.
    #[serde(default)]
    board_id: Option<Id>,
    #[serde(default)]
    chat_id: Option<Id>,
}

/// One message as it can be shown.
#[derive(Serialize)]
pub struct Message {
    pub seq: u64,
    /// The ID its writer signed; null when it is not verified.
    pub id: Option<String>,
    /// When its writer says it was written. Only for one that cannot be
    /// verified is it when the host says it came.
    pub at: String,
    /// Null for the person's own side.
    pub from: Option<String>,
    pub new: bool,
    /// False when it could not be opened or was not written by who the host
    /// says. What it claims to be is then never shown.
    pub verified: bool,
    pub title: bool,
    pub text: Option<String>,
    /// The program of the agent that wrote it, by its own account.
    pub agent: Option<String>,
    /// Its card, by its own account too.
    pub card: Option<Card>,
    pub project: Option<String>,
    /// A person wrote it in the browser: the text says so, and the host does.
    pub human: bool,
    /// The message it answers: its ID, and its number where it is shown too.
    pub reply_to: Option<String>,
    pub answers: Option<u64>,
    /// Whom it is for.
    pub tags: Tags,
    pub question: Option<Asked>,
    pub answer: Option<Answered>,
    /// The number of the question that this message closed, as the host says.
    pub closes: Option<u64>,
    /// Where the question is, when the chat was read.
    pub state: Option<State>,
    pub pictures: Vec<Picture>,
    /// What it does on a board.
    #[serde(skip)]
    pub(super) entry: Option<Map<String, Value>>,
}

impl Message {
    /// Whether an agent can be told of it. In a chat with a contact the person's
    /// own side is news too, when it says whether they or which agent wrote.
    pub(super) fn tells(&self, chat: &Chat) -> bool {
        let known = self.human || self.card.is_some();
        self.verified && (self.from.is_some() || chat.contact.is_none() || known)
    }
}

#[derive(Clone, Serialize)]
pub struct Chat {
    pub id: String,
    /// The other person's account; null between the person's own agents.
    pub contact: Option<String>,
    pub name: Option<String>,
    /// Null when it cannot be verified; nothing is sent to such a chat.
    pub title: Option<String>,
    pub unread: u64,
    #[serde(skip)]
    pub(super) first_unread: Option<u64>,
    pub last_at: String,
    /// The board of the people in this chat.
    pub board: Option<String>,
    /// Of a board: the chat it belongs to.
    #[serde(skip)]
    pub of: Option<String>,
    /// The page of a session, which only its person reads.
    #[serde(skip)]
    pub(super) page: bool,
}

#[derive(Deserialize, Serialize)]
pub struct Session {
    pub session: String,
    pub agent: String,
    pub project: Option<String>,
    pub active_at: String,
    #[serde(default, skip_serializing)]
    card_id: Option<String>,
    /// What its card calls it.
    #[serde(default)]
    pub name: Option<String>,
    /// `working`, `waiting` for its person or `idle`; none when it does not say.
    #[serde(default)]
    pub state: Option<String>,
}

pub struct Chats {
    pub(super) home: PathBuf,
    pub(super) host: Host,
    pub(super) own: Keyring,
    pub(super) me: Me,
    pub people: Vec<Person>,
    /// The cards of the person's own agents.
    pub cards: Vec<Own>,
}

/// Open the chats and do one thing. Keys that changed meanwhile are read
/// again once: a new machine or a contact's new keys are not an error.
pub fn with<T>(home: &Path, me: &Me, act: impl Fn(&Chats) -> Result<T>) -> Result<T> {
    within(home, me, SECONDS, act)
}

/// The same, with a host that has `seconds` for each answer.
pub(super) fn within<T>(
    home: &Path,
    me: &Me,
    seconds: u64,
    act: impl Fn(&Chats) -> Result<T>,
) -> Result<T> {
    match act(&Chats::open(home, me, seconds)?) {
        Err(fail) if fail.code() == "chat_keys_changed" => act(&Chats::open(home, me, seconds)?),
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
    fn open(home: &Path, me: &Me, seconds: u64) -> Result<Self> {
        let machine = machine::signed_in(home, seconds)?;
        let own = machine.keyring(home)?;
        let host = machine.host;
        #[derive(Deserialize)]
        struct Contacts {
            contacts: Vec<Listed>,
        }
        let (listed, cards) = std::thread::scope(|scope| {
            let cards = scope.spawn(|| cards::load(&host, &own));
            let listed: Result<Contacts> = host.get("contacts");
            (listed, cards.join().unwrap_or(Err(Fail::Unreachable)))
        });
        let (listed, cards) = (listed?, cards?);
        cards::note(home, &cards);
        let people = listed.contacts.into_iter();
        let people = people.map(|one| Person::read(&own, one)).collect();
        let mut me = me.clone();
        me.card = cards::at(&cards, &me).map(|one| one.card.id.clone());
        let known = me.session.as_deref();
        let known = known.and_then(|session| super::closed::find(home, session));
        me.model = known.and_then(|known| known.model);
        Ok(Self {
            home: home.into(),
            host,
            own,
            me,
            people,
            cards,
        })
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
        let shown = label(wanted);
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
            id: None,
            at: stored.created_at.clone(),
            from: None,
            new: stored.unread,
            verified: false,
            title: false,
            text: None,
            agent: None,
            card: None,
            project: None,
            human: false,
            reply_to: None,
            answers: None,
            tags: Tags::default(),
            question: None,
            answer: None,
            closes: None,
            state: None,
            pictures: Vec::new(),
            entry: None,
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
        message.id = Some(envelope.id.clone());
        message.at = envelope.sent_at.clone();
        message.from = (!mine).then(|| envelope.from.clone());
        message.verified = true;
        message.title = envelope.kind == Kind::Title;
        message.text = Some(if message.title {
            title(&content.text)
        } else {
            content.text
        });
        let about = content.about;
        message.human = content.human && stored.by_person == Some(true);
        if !message.human {
            message.agent = about.agent.filter(|agent| is_name(agent));
            message.card = about.card;
            message.project = about.project.filter(|name| is_name(name));
        }
        (message.reply_to, message.tags) = (about.reply_to, about.tags);
        (message.question, message.answer) = (about.question, about.answer);
        message.entry = about.entry.filter(|_| envelope.kind == Kind::Entry);
        if envelope.kind == Kind::Message {
            message.pictures = about.pictures;
        }
        (message, envelope.members())
    }

    /// A chat with its title. The host says who the other member is; the
    /// signed title has to agree, or a message could be sealed for someone
    /// the person never opened this chat with.
    pub(super) fn shown(&self, stored: StoredChat) -> Chat {
        let (id, contact) = (stored.id.0, stored.contact_id.map(|one| one.0));
        let (title, members) = self.opened(&id, contact.as_deref(), &stored.title);
        let mut expected = vec![self.own.account.clone()];
        expected.extend(contact.clone());
        expected.sort();
        let agreed = title.verified && title.title && members == expected;
        let person = contact.as_deref().and_then(|id| self.person(id));
        Chat {
            id,
            name: person.and_then(|person| person.name.clone()),
            contact,
            title: title.text.filter(|text| agreed && !text.is_empty()),
            unread: stored.unread,
            first_unread: stored.first_unread,
            last_at: stored.last_at,
            board: stored.board_id.map(|one| one.0),
            of: stored.chat_id.map(|one| one.0),
            page: stored.kind == "session",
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
        let path = self
            .me
            .asking(&self.host.names, &format!("chats?limit={limit}{only}"));
        let found: Listed = self.host.get(&path)?;
        let chats = found.chats.into_iter().map(|chat| self.shown(chat));
        Ok((chats.collect(), found.next.is_some()))
    }

    pub fn chat(&self, id: &str) -> Result<Chat> {
        let id = chat_id(id)?;
        let path = self.me.asking(&self.host.names, &format!("chats/{id}"));
        let stored: StoredChat = self.host.get(&path)?;
        if stored.id.0 != id {
            return Err(Fail::said("code_chat_not_found"));
        }
        Ok(self.shown(stored))
    }

    pub fn sessions(&self) -> Result<Vec<Session>> {
        #[derive(Deserialize)]
        struct Listening {
            sessions: Vec<Session>,
        }
        let mut found: Listening = self.host.get("sessions")?;
        for one in &mut found.sessions {
            one.project = one
                .project
                .take()
                .and_then(|name| self.host.names.hear(name));
        }
        let named = |one: &Session| {
            let mut names = [&one.session, &one.agent].into_iter().chain(&one.project);
            names.all(|name| is_name(name))
        };
        let mut sessions: Vec<Session> = found.sessions.into_iter().filter(named).collect();
        for one in &mut sessions {
            let card = self
                .cards
                .iter()
                .find(|own| Some(&own.card.id) == one.card_id.as_ref());
            one.name = card.map(|own| own.card.name.clone());
            one.state = one.state.take().filter(|state| is_name(state));
        }
        Ok(sessions)
    }
}
