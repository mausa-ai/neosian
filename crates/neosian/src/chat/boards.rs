//! The boards of a person's agents on the host. One is for the person's own
//! agents, or it belongs to a chat and to everyone in that. Which projects use
//! it is noted for the person alone.

use std::time::Instant;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::board::{Board, Entry, Who, fold};
use super::calling::Aim;
use super::envelope::Kind;
use super::host::{Fail, Result};
use super::keys::Bundle;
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
    /// The board that it went on as, in a chat with a contact.
    pub goes_on: Option<String>,
    pub(super) version: u64,
    /// All that is noted, so that what a later version adds is not lost.
    pub(super) kept: Map<String, Value>,
}

/// A board that was read to its end.
pub struct Held {
    pub chat: Chat,
    pub board: Board,
    pub goes_on: Option<String>,
    pub(super) messages: Vec<Message>,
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
    fn fold(&mut self) {
        refuse_repeats(&mut self.messages);
        let entries: Vec<Entry> = self.messages.iter().filter_map(entry).collect();
        self.board = fold(&entries);
    }

    pub(super) fn last(&self) -> u64 {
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
        let projects = noted.map(str::to_owned).collect();
        let goes_on = kept.get("goes_on").and_then(Value::as_str);
        Listed {
            chat,
            projects,
            goes_on: goes_on.map(str::to_owned),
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

    /// A board by the beginning of its ID or of its chat's, or by its title.
    pub fn find_board(&self, wanted: &str) -> Result<Listed> {
        let wanted = wanted.trim();
        let called = |one: &Listed| {
            let title = one.chat.title.as_deref().unwrap_or_default();
            let of = one.chat.of.as_deref().unwrap_or_default();
            // One that went on elsewhere is only meant where its ID is given.
            let now = title.to_lowercase() == wanted.to_lowercase() || names(wanted, of);
            names(wanted, &one.chat.id) || now && one.goes_on.is_none()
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

    pub fn hold(&self, one: Listed) -> Result<Held> {
        self.hold_until(one, None)
    }

    /// Read a board to its end, or not at all when that takes too long.
    pub fn hold_until(&self, one: Listed, until: Option<Instant>) -> Result<Held> {
        let mut held = Held {
            chat: one.chat,
            board: Board::default(),
            goes_on: one.goes_on,
            messages: Vec::new(),
        };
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

    /// What the person keeps about a board, for `seal_own`'s one reader.
    pub(super) fn noting(&self, board: &str, kept: &Map<String, Value>) -> String {
        self.own.seal_own(NOTE, &[board], &json!(kept))
    }

    /// Make a board, for a chat and everyone in it when there is one. The
    /// project here uses it.
    pub fn create_board(&self, named: &str, chat: Option<&Chat>) -> Result<Listed> {
        let projects: Vec<&String> = self.me.project.iter().collect();
        self.begin_board(named, chat, json!({"projects": projects}), |_, _| {
            Ok(json!({}))
        })
    }

    /// `more` gives what else the request holds, for the new board's ID and
    /// everyone who reads it.
    pub(super) fn begin_board(
        &self,
        named: &str,
        chat: Option<&Chat>,
        note: Value,
        more: impl FnOnce(&str, &[Bundle]) -> Result<Value>,
    ) -> Result<Listed> {
        let id = uuid::Uuid::new_v4().to_string();
        let contact = chat.and_then(|chat| chat.contact.as_deref());
        let members = self.members(contact)?;
        let about = self.about(contact, None);
        let mut kept = note.as_object().cloned().unwrap_or_default();
        kept.insert("v".into(), json!(1));
        let mut body = more(&id, &members)?;
        for (key, value) in [
            ("id", json!(id)),
            ("kind", json!("board")),
            ("contact_id", json!(contact)),
            ("chat_id", json!(chat.map(|chat| &chat.id))),
            ("note", json!(self.noting(&id, &kept))),
            (
                "title",
                json!(self.envelope(&members, (&id, Kind::Title), &title(named), &about)?),
            ),
        ] {
            body[key] = value;
        }
        match self.host.post::<StoredChat>("chats", &body) {
            Ok(stored) => Ok(self.listed(stored)),
            // The ID is this board's alone: finding it means it was made.
            Err(Fail::Unreachable) => self
                .find_board(&id)
                .map_err(|_| Fail::Said(super::words::say("unconfirmed"))),
            Err(fail) => Err(fail),
        }
    }

    /// Note that the project here uses a board, or does not any more.
    pub fn use_board(&self, mut one: Listed, uses: bool) -> Result<Listed> {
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
        #[derive(Deserialize)]
        struct Saved {
            version: u64,
        }
        let sealed = self.noting(&one.chat.id, &one.kept);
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
    pub(super) fn mark(&self) -> Option<String> {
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
