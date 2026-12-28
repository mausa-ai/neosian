//! A board comes to a chat. Between the same people it goes there as it is. For
//! a contact a new one begins with what still holds: the goal, the open tasks
//! and the decisions. What is finished or dropped, and how things were worded
//! before, was written when nobody else read it, and stays behind.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use super::board::{Entry, Task, Who, fold};
use super::boards::{Held, Listed};
use super::card::Card;
use super::envelope::{About, Envelope, Kind};
use super::host::{Fail, Result};
use super::service::{Chat, Chats, Message, title};
use super::words::board::fill;

/// The most a new board begins with, its first entry among it.
const MOST: usize = 300;

/// One entry of the old board as the new one begins with it. It keeps its ID,
/// so a task keeps its name.
struct Old {
    id: String,
    seq: u64,
    /// When it was written, which the new entry tells: it is signed anew.
    at: String,
    agent: Option<String>,
    card: Option<Card>,
    said: Map<String, Value>,
}

/// What a contact would get of a board.
pub struct Brought {
    /// What the board is called, which the contact reads too.
    title: String,
    entries: Vec<Old>,
    /// The last entry that was read: what comes later was not shown.
    last: u64,
    /// How many finished and dropped tasks stay behind.
    pub left: usize,
}

fn said<'a>(message: &'a Message, key: &str) -> Option<&'a str> {
    message.entry.as_ref()?.get(key)?.as_str()
}

impl Held {
    /// The last entry that did one of `does` at `at`, about `task` if any.
    fn wrote(&self, does: &[&str], task: Option<&str>, at: &str) -> Option<&Message> {
        self.messages.iter().rev().find(|message| {
            let fits = said(message, "do").is_some_and(|what| does.contains(&what));
            let about = task.is_none_or(|task| {
                said(message, "task").is_some_and(|one| one.eq_ignore_ascii_case(task))
            });
            message.verified && message.at == at && fits && about
        })
    }

    fn with_id(&self, id: &str) -> Option<&Message> {
        let mut messages = self.messages.iter();
        messages.find(|message| message.id.as_deref() == Some(id))
    }

    /// What still holds. Its words are those that stand on the board now.
    pub fn brought(&self) -> Brought {
        let board = &self.board;
        let open: Vec<&Task> = board.tasks.iter().filter(|task| task.is_open()).collect();
        let ids: BTreeSet<&str> = open.iter().map(|task| task.id.as_str()).collect();
        let after = |id: &Option<String>| id.clone().filter(|id| ids.contains(id.as_str()));
        let mut entries = Vec::new();
        let mut keep = |message: Option<&Message>, mut new: Value| {
            let Some((message, id)) = message.and_then(|one| Some((one, one.id.clone()?))) else {
                return;
            };
            let said = message.entry.clone().unwrap_or_default();
            if let Some(mark) = said.get("session").filter(|_| !message.human) {
                new["session"] = mark.clone();
            }
            new["at"] = json!(message.at);
            entries.push(Old {
                id,
                seq: message.seq,
                at: message.at.clone(),
                agent: message.agent.clone(),
                card: message.card.clone(),
                said: new.as_object().expect("an entry is an object").clone(),
            });
        };
        if let Some(goal) = &board.goal {
            let message = self.wrote(&["goal"], None, &goal.at);
            keep(message, json!({"do": "goal", "text": goal.text}));
        }
        for task in &open {
            // Whoever writes for a person cannot say that the person holds it.
            let holder = task.holder.as_ref().filter(|holder| !holder.human);
            let claim = task.claim.as_deref().filter(|_| holder.is_some());
            let link = task.link.as_ref();
            keep(
                self.with_id(&task.id),
                json!({"do": "task", "title": task.title, "note": task.note,
                    "link": link.map(|link| &link.address),
                    "finishes": link.is_some_and(|link| link.finishes),
                    "after": after(&task.after), "take": claim == Some(&task.id)}),
            );
            if let Some(claim) = claim.filter(|claim| *claim != task.id) {
                let new = json!({"do": "take", "task": task.id});
                keep(self.with_id(claim), new);
            }
            let sign = task.sign.as_ref().filter(|_| holder.is_some());
            let Some(sign) = sign else { continue };
            let wrote = |does| self.wrote(does, Some(&task.id), &sign.at);
            if let Some(waits) = &task.waits {
                let new = json!({"do": "wait", "task": task.id, "text": waits});
                keep(wrote(&["wait"]), new);
            } else if let Some(text) = &sign.text {
                let new = json!({"do": "sign", "task": task.id, "text": text});
                keep(wrote(&["sign"]), new);
            }
        }
        for one in &board.decisions {
            let by = if one.human || one.by.human {
                "human"
            } else {
                "agent"
            };
            let new = json!({"do": "decision", "text": one.text, "by": by});
            keep(self.with_id(&one.id), new);
        }
        // A task comes before what was done with it, whatever the clocks said.
        entries.sort_by_key(|one| one.seq);
        Brought {
            title: self.chat.title.clone().unwrap_or_default(),
            entries,
            last: self.last(),
            left: board.tasks.len() - open.len(),
        }
    }
}

impl Brought {
    fn first(&self) -> Value {
        json!({"do": "brought", "count": self.entries.len(), "left": self.left})
    }

    /// Names exactly this, so that nothing else goes out than what was shown.
    pub fn mark(&self, chat: &str) -> String {
        let all: Vec<Value> = self.entries.iter().map(|old| json!(old.said)).collect();
        let all = json!([chat, self.title, self.first(), all]).to_string();
        crate::clients::receipt::sha256(all.as_bytes())[..8].to_owned()
    }

    /// The new board as the contact would see it, before there is one.
    pub fn shown(&self, old: &Held, chat: &Chat, me: &Who) -> Held {
        let who = |old: &Old| Who {
            mine: true,
            card: old.card.as_ref().map(|card| card.id.clone()),
            name: old.card.as_ref().map(|card| card.name.clone()),
            ..Who::default()
        };
        let entries = self.entries.iter().map(|old| Entry {
            id: old.id.clone(),
            at: old.at.clone(),
            who: old.card.as_ref().map_or_else(|| me.clone(), |_| who(old)),
            said: old.said.clone(),
        });
        let entries: Vec<Entry> = entries.collect();
        Held {
            chat: Chat {
                contact: chat.contact.clone(),
                name: chat.name.clone(),
                of: Some(chat.id.clone()),
                ..old.chat.clone()
            },
            board: fold(&entries),
            goes_on: None,
            messages: Vec::new(),
        }
    }
}

impl Chats {
    /// Put a board into a chat between the same people.
    pub fn move_board(&self, board: &Chat, chat: &Chat) -> Result<Listed> {
        let path = format!("chats/{}/board", chat.id);
        let _: Value = self.host.put(&path, &json!({"board_id": board.id}))?;
        self.find_board(&board.id)
    }

    /// Open the board of a chat with a contact, with what `brought` holds of
    /// `old`, and note on that one in the same step where it goes on.
    pub fn bring_board(&self, old: &Listed, brought: &Brought, chat: &Chat) -> Result<Listed> {
        if brought.entries.len() >= MOST {
            let most = (MOST - 1).to_string();
            return Err(Fail::Said(fill("too_many", &[("most", &most)])));
        }
        let own = self.signs()?;
        let about = |card: Option<Card>, agent: Option<String>, said: &Map<String, Value>| About {
            agent,
            card,
            entry: Some(said.clone()),
            ..About::default()
        };
        let first = self.first(&brought.first());
        let note = json!({"projects": old.projects});
        self.begin_board(&brought.title, Some(chat), note, |id, members| {
            let place = (id, Kind::Entry);
            let me = self.me.agent.clone();
            let begins = about(own.clone(), me.clone(), &first);
            let mut entries = vec![self.envelope(members, place, "brought", &begins)?];
            for one in &brought.entries {
                // What the person wrote, this agent brings along.
                let (card, agent) = match &one.card {
                    Some(card) => (Some(card.clone()), one.agent.clone()),
                    None => (own.clone(), me.clone()),
                };
                let about = about(card, agent, &one.said);
                let text = |key: &str| one.said.get(key).and_then(Value::as_str);
                let words = text("title").or(text("text")).or(text("do"));
                let words = title(words.unwrap_or_default());
                let id = one.id.clone();
                let sealed = Envelope::write_as(id, &self.own, members, place, &words, &about);
                entries.push(sealed.map_err(|_| Fail::said("code_chat_keys_changed"))?);
            }
            let mut kept = old.kept.clone();
            kept.insert("v".into(), json!(1));
            kept.insert("projects".into(), json!([]));
            kept.insert("goes_on".into(), json!(id));
            let note = self.noting(&old.chat.id, &kept);
            let old = json!({"board_id": old.chat.id, "note": note, "replaces": old.version,
                "last_seq": brought.last});
            Ok(json!({"entries": entries, "in_place_of": old}))
        })
    }

    /// An entry of this session.
    fn first(&self, said: &Value) -> Map<String, Value> {
        let mut said = said.as_object().expect("an entry is an object").clone();
        said.extend(self.mark().map(|mark| ("session".into(), json!(mark))));
        said
    }
}
