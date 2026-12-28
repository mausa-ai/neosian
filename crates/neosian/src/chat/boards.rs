//! The boards of a person's agents on the host. The person has one of their
//! own for each project; one with a contact is opened on purpose, and which
//! projects use it is noted for the person alone.

use std::time::Instant;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::board::{Board, Entry, Who, fold};
use super::calling::Aim;
use super::envelope::Kind;
use super::host::{Fail, Result};
use super::keys::Keyring;
use super::reading::{Window, refuse_repeats};
use super::service::{Chat, Chats, Message, StoredChat, title};
use super::words::board::{fill, say};
use super::writing::{Said, Target};
use crate::store::time::Stamp;

const NOTE: &str = "board note";
/// The most entries the host gives at once, and the most it keeps.
const PAGE: usize = 200;
const ENTRIES: u64 = 5_000;
/// Lists of a hundred boards; an account holds fewer.
const LISTS: usize = 60;
/// How much of an ID names a board or a task, and the least that does.
pub const SHOWN: usize = 8;
const LEAST: usize = 4;

/// A board as it is listed.
pub struct Listed {
    pub chat: Chat,
    /// The person's projects that use it.
    pub projects: Vec<String>,
    version: u64,
    /// All that is noted, so that what a later version adds is not lost.
    kept: Map<String, Value>,
}

/// A board that was read to its end.
pub struct Held {
    pub chat: Chat,
    pub board: Board,
    messages: Vec<Message>,
}

fn entry(message: &Message) -> Option<Entry> {
    let id = message.id.clone().filter(|_| message.verified)?;
    Some(Entry {
        id,
        at: message.at.clone(),
        who: who(message),
        said: message.entry.clone()?,
    })
}

fn who(message: &Message) -> Who {
    let card = message.card.as_ref();
    Who {
        mine: message.from.is_none(),
        card: card.map(|card| card.id.clone()),
        name: card.map(|card| card.name.clone()),
        session: None,
        human: message.human,
    }
}

/// Whether `wanted` is the beginning of `id`, long enough to name one.
pub fn names(wanted: &str, id: &str) -> bool {
    wanted.len() >= LEAST && id.starts_with(&wanted.to_ascii_lowercase())
}

pub fn short(id: &str) -> &str {
    id.get(..SHOWN).unwrap_or(id)
}

impl Listed {
    pub fn here(&self, project: &str) -> bool {
        self.projects.iter().any(|one| one == project)
    }
}

impl Held {
    fn new(chat: Chat, messages: Vec<Message>) -> Self {
        let mut held = Self {
            chat,
            board: Board::default(),
            messages,
        };
        held.fold();
        held
    }

    fn fold(&mut self) {
        refuse_repeats(&mut self.messages);
        let entries: Vec<Entry> = self.messages.iter().filter_map(entry).collect();
        self.board = fold(&entries);
    }

    fn last(&self) -> u64 {
        self.messages.last().map_or(0, |message| message.seq)
    }

    pub fn is_full(&self) -> bool {
        self.last() >= ENTRIES
    }
}

/// The board and the place on it of the one task that `wanted` names by the
/// beginning of its ID. A contact can choose an ID that begins like another
/// one, so the answer to several names each in full.
pub fn find_task(boards: &[Held], wanted: &str) -> Result<(usize, usize)> {
    let mut found = Vec::new();
    for (board, held) in boards.iter().enumerate() {
        let tasks = held.board.tasks.iter().enumerate();
        let named = tasks.filter(|(_, task)| names(wanted, &task.id));
        found.extend(named.map(|(at, task)| (board, at, task.id.as_str())));
    }
    let shown = super::people::one_line(wanted, 40);
    match found.as_slice() {
        [(board, at, _)] => Ok((*board, *at)),
        [] => Err(Fail::Said(fill("no_task", &[("task", &shown)]))),
        several => {
            let ids: Vec<&str> = several.iter().take(3).map(|(_, _, id)| *id).collect();
            let words = [("task", &*shown), ("tasks", &ids.join(", "))];
            Err(Fail::Said(fill("many_tasks", &words)))
        }
    }
}

/// Every machine and browser of the person knows the ID of a project's own board.
pub fn board_id(own: &Keyring, project: &str) -> String {
    let seed = own.own_seed("board", &[project]);
    let first = seed.first_chunk::<16>().expect("32 bytes hold 16");
    uuid::Builder::from_random_bytes(*first)
        .into_uuid()
        .to_string()
}

impl Chats {
    fn listed(&self, stored: StoredChat) -> Listed {
        let version = stored.note_version;
        let id = stored.id.0.clone();
        let note = stored.note.as_deref();
        let kept = note.and_then(|note| self.own.open_own(NOTE, &[&id], note).ok());
        let kept = kept
            .and_then(|kept| kept.as_object().cloned())
            .unwrap_or_default();
        let chat = self.shown(stored);
        let noted = kept.get("projects").and_then(Value::as_array);
        let noted = noted.into_iter().flatten().filter_map(Value::as_str);
        let mut projects: Vec<String> = noted.map(str::to_owned).collect();
        if chat.contact.is_none() {
            // Its own project, whatever it is called now.
            let known = chat.title.iter().chain(&self.me.project);
            let own = known.filter(|name| board_id(&self.own, name) == chat.id);
            projects = own.take(1).cloned().collect();
        }
        Listed {
            chat,
            projects,
            version,
            kept,
        }
    }

    pub fn boards(&self) -> Result<Vec<Listed>> {
        #[derive(Deserialize)]
        struct Found {
            chats: Vec<StoredChat>,
            next: Option<String>,
        }
        let first = "chats?kind=board&limit=100";
        let (mut boards, mut path) = (Vec::new(), first.to_owned());
        for _ in 0..LISTS {
            let found: Found = self.host.get(&path)?;
            // A host without boards answers with chats.
            let one = found.chats.into_iter().filter(|one| one.kind == "board");
            let before = boards.len();
            boards.extend(one.map(|one| self.listed(one)));
            let next = found.next.filter(|_| boards.len() > before);
            match next.filter(|at| Stamp::parse(at).is_ok()) {
                Some(at) => path = format!("{first}&before={}", at.replace('+', "%2B")),
                None => break,
            }
        }
        Ok(boards)
    }

    /// The boards of the project here, the person's own one first.
    pub fn boards_here(&self) -> Result<Vec<Listed>> {
        let Some(project) = self.me.project.as_deref() else {
            return Ok(Vec::new());
        };
        let mut found = self.boards()?;
        found.retain(|one| one.here(project));
        found.sort_by_key(|one| one.chat.contact.is_some());
        Ok(found)
    }

    /// A board by the beginning of its ID or by its title.
    pub fn find_board(&self, wanted: &str) -> Result<Listed> {
        let wanted = wanted.trim();
        let called = |one: &Listed| {
            let title = one.chat.title.as_deref().unwrap_or_default();
            names(wanted, &one.chat.id) || title.to_lowercase() == wanted.to_lowercase()
        };
        let mut found = self.boards()?.into_iter().filter(called);
        let words = [("board", title(wanted))];
        let words = words.each_ref().map(|(key, value)| (*key, value.as_str()));
        match (found.next(), found.next()) {
            (Some(one), None) => Ok(one),
            (Some(_), Some(_)) => Err(Fail::Said(fill("many_boards", &words))),
            _ => Err(Fail::Said(fill("no_board", &words))),
        }
    }

    pub fn hold(&self, chat: Chat) -> Result<Held> {
        self.hold_until(chat, None)
    }

    /// Read a board to its end, or not at all when that takes too long.
    pub fn hold_until(&self, chat: Chat, until: Option<Instant>) -> Result<Held> {
        let mut held = Held::new(chat, Vec::new());
        self.newer(&mut held, until)?;
        Ok(held)
    }

    /// Read what was written since, and fold it all again.
    fn newer(&self, held: &mut Held, until: Option<Instant>) -> Result<()> {
        loop {
            if until.is_some_and(|until| Instant::now() >= until) {
                return Err(Fail::Unreachable);
            }
            let after = held.last();
            let window = Window {
                after: Some(after),
                before: None,
                limit: PAGE,
            };
            let (found, more) = self.served(&held.chat, &window)?;
            held.messages.extend(found);
            // A host that gives nothing new cannot keep anyone reading.
            if !more || held.last() <= after {
                held.fold();
                return Ok(());
            }
        }
    }

    /// The project's own board, made by the first who writes on it.
    pub fn own_board(&self) -> Result<Chat> {
        let project = self.me.project.as_deref();
        let project = project.ok_or_else(|| Fail::Said(say("no_project")))?;
        let id = board_id(&self.own, project);
        match self.chat(&id) {
            Err(fail) if fail.code() == "chat_not_found" => {}
            found => return found,
        }
        match self.begin_board(&id, None, project) {
            // Another session made it at the same moment.
            Err(fail) if fail.code() == "conflict" => self.chat(&id),
            made => made,
        }
    }

    fn begin_board(&self, id: &str, contact: Option<&str>, named: &str) -> Result<Chat> {
        let members = self.members(contact)?;
        let about = self.about(contact, None);
        let title = self.envelope(&members, (id, Kind::Title), &title(named), &about)?;
        let body = json!({"id": id, "kind": "board", "contact_id": contact, "title": title});
        match self.host.post::<StoredChat>("chats", &body) {
            Ok(stored) => Ok(self.shown(stored)),
            Err(Fail::Unreachable) => self
                .chat(id)
                .map_err(|_| Fail::Said(super::words::say("unconfirmed"))),
            Err(fail) => Err(fail),
        }
    }

    /// Open a board with a contact, and use it in the project here.
    pub fn open_board(&self, contact: &str, title: &str) -> Result<Listed> {
        let contact = self.find(contact)?.id.clone();
        let id = uuid::Uuid::new_v4().to_string();
        self.begin_board(&id, Some(&contact), title)?;
        let made = self.find_board(&id)?;
        match self.me.project {
            Some(_) => self.use_board(made, true),
            None => Ok(made),
        }
    }

    /// Note that the project here uses a shared board, or does not any more.
    pub fn use_board(&self, mut one: Listed, uses: bool) -> Result<Listed> {
        if one.chat.contact.is_none() {
            return Err(Fail::Said(say("own_board")));
        }
        let project = self.me.project.as_deref();
        let project = project.ok_or_else(|| Fail::Said(say("no_project")))?;
        if one.here(project) == uses {
            return Ok(one);
        }
        one.projects.retain(|name| name != project);
        if uses {
            one.projects.push(project.to_owned());
        }
        one.kept.insert("v".into(), json!(1));
        one.kept.insert("projects".into(), json!(one.projects));
        let sealed = self.own.seal_own(NOTE, &[&one.chat.id], &json!(one.kept));
        #[derive(Deserialize)]
        struct Saved {
            version: u64,
        }
        let body = json!({"note": sealed, "replaces": one.version});
        let path = format!("chats/{}/note", one.chat.id);
        let saved: Saved = self.host.put(&path, &body)?;
        one.version = saved.version;
        Ok(one)
    }

    /// Write one entry and read the board again: what counts is what every
    /// reader makes of it. The answer is the entry's ID and its writer.
    pub fn write_entry(&self, held: &mut Held, said: &Value) -> Result<(String, Who)> {
        if held.is_full() {
            return Err(Fail::Said(say("full")));
        }
        let mut said = said.as_object().expect("an entry is an object").clone();
        said.extend(self.mark().map(|mark| ("session".into(), json!(mark))));
        let said = &said;
        let text = |key: &str| said.get(key).and_then(Value::as_str);
        let words = text("title").or(text("text")).or(text("do"));
        let words = title(words.unwrap_or_default());
        let written = Said::Entry(said, &words);
        let sent = self.send(&held.chat, &written, &Target::default(), &Aim::default())?;
        // It is written: a look that fails now must not lead to a second one.
        self.newer(held, None)
            .map_err(|_| Fail::Said(say("written_unseen")))?;
        let own = held.messages.iter().find(|one| one.seq == sent.seq);
        own.and_then(entry)
            .map(|entry| (entry.id.clone(), entry.writer()))
            .ok_or_else(|| Fail::Said(say("written_unseen")))
    }

    /// What tells this session from others of the same agent on a board. The
    /// other side of a shared one learns no more than that.
    fn mark(&self) -> Option<String> {
        let session = self.me.session.as_deref()?;
        let seed = self.own.own_seed("board session", &[session]);
        let first = seed.first_chunk::<8>().expect("32 bytes hold 8");
        Some(format!("{:016x}", u64::from_be_bytes(*first)))
    }

    /// This agent as the entries it wrote show it.
    pub fn writer(&self) -> Who {
        Who {
            mine: true,
            card: self.me.card.clone(),
            name: self.card().map(|own| own.card.name.clone()),
            session: self.mark(),
            human: false,
        }
    }
}
