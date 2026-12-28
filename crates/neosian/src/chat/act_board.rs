//! One request about boards, as the tool makes it: what it writes fits the
//! task as it stands, and afterwards the board says whether it counted.

use std::path::Path;

use serde_json::{Value, json};

use super::act::{Answer, heard, may_write};
use super::board::{LINE_CHARS, State, TEXT_CHARS, TITLE_CHARS, Task, Who, link};
use super::boards::{Held, short};
use super::host::{Fail, Result};
use super::pulls;
use super::service::{Chats, with};
use super::session::Me;
use super::show;
use super::show_board as shown;
use super::words::board::{fill, say};

pub const COMMANDS: [&str; 16] = [
    "show", "add", "take", "sign", "wait", "done", "back", "edit", "drop", "reopen", "goal",
    "decide", "boards", "open", "use", "leave",
];

#[derive(Default)]
pub struct Request {
    pub command: String,
    pub board: Option<String>,
    /// The beginning of its ID.
    pub task: Option<String>,
    pub title: Option<String>,
    pub text: Option<String>,
    pub link: Option<String>,
    pub contact: Option<String>,
    pub take: bool,
    pub take_over: bool,
    pub by_user: bool,
    pub session: Option<String>,
}

fn given(value: Option<&String>) -> Option<&str> {
    value
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
}

/// A text that is kept whole, or the request is refused.
fn within(text: &str, most: usize) -> Result<&str> {
    if text.chars().count() > most {
        let most = most.to_string();
        return Err(Fail::Said(fill("too_long", &[("most", &most)])));
    }
    Ok(text)
}

fn held(task: &Task, holder: &Who, key: &str, chat: &super::service::Chat) -> Fail {
    let who = shown::who(holder, None, chat);
    let since = task.since.as_deref().map(show::at);
    let words = [
        ("task", short(&task.id)),
        ("who", &who),
        ("at", &since.unwrap_or_default()),
    ];
    Fail::Said(fill(key, &words))
}

impl Request {
    fn need<'a>(&self, field: &str, value: Option<&'a String>) -> Result<&'a str> {
        let words = [("command", self.command.as_str()), ("field", field)];
        given(value).ok_or_else(|| Fail::Said(fill("needs_field", &words)))
    }

    /// Do it. `agent` is who writes, as the other side sees it.
    pub fn act(&self, home: &Path, agent: Option<&str>) -> Result<Answer> {
        let me = Me::here(agent, self.session.as_deref());
        with(home, &me, |chats| match self.command.as_str() {
            "boards" => {
                let found = chats.boards()?;
                self.heard(home, found.iter().any(|one| one.chat.contact.is_some()));
                Ok(Answer {
                    text: shown::boards(&found),
                    json: json!({"boards": found.iter().map(shown::listed).collect::<Vec<_>>()}),
                })
            }
            "show" => self.show(home, chats),
            "open" | "use" | "leave" => self.share(home, chats),
            "add" | "goal" | "decide" => self.write(home, chats),
            other if COMMANDS.contains(&other) => self.change(home, chats),
            other => Err(Fail::Said(fill("bad_command", &[("command", other)]))),
        })
    }

    fn heard(&self, home: &Path, contact: bool) {
        heard(home, self.session.as_deref(), contact);
    }

    /// On a shared board nobody writes in a turn that nobody watches.
    fn may_write(&self, home: &Path, held: &Held) -> Result<()> {
        match held.chat.contact {
            Some(_) => may_write(home, self.session.as_deref()),
            None => Ok(()),
        }
    }

    /// The boards this request can mean, read to their end.
    fn boards(&self, home: &Path, chats: &Chats) -> Result<Vec<Held>> {
        let found = match given(self.board.as_ref()) {
            Some(wanted) => vec![chats.find_board(wanted)?],
            None => chats.boards_here()?,
        };
        let held: Result<Vec<Held>> = found.into_iter().map(|one| chats.hold(one.chat)).collect();
        let held = held?;
        self.heard(home, held.iter().any(|one| one.chat.contact.is_some()));
        Ok(held)
    }

    fn show(&self, home: &Path, chats: &Chats) -> Result<Answer> {
        let mut boards = self.boards(home, chats)?;
        if chats.me.project.is_none() && self.board.is_none() {
            return Err(Fail::Said(say("no_project")));
        }
        let me = chats.writer();
        if let Some(wanted) = given(self.task.as_ref()) {
            let (held, task) = one(&mut boards, wanted)?;
            return Ok(Answer {
                text: shown::task(&held.board.tasks[task], &me, &held.chat),
                json: json!({"board": held.chat.id, "task": held.board.tasks[task]}),
            });
        }
        for held in &mut boards {
            // Nothing is lost when this does not work: the next look does it.
            if me.card.is_some() && self.may_write(home, held).is_ok() {
                let _ = settle(chats, held, &me);
            }
        }
        let parts: Vec<String> = boards.iter().map(|one| shown::board(one, &me)).collect();
        let text = match parts.is_empty() {
            true => say("nothing_here"),
            false => parts.join("\n\n"),
        };
        let json: Vec<Value> = boards.iter().map(shown::held).collect();
        Ok(Answer {
            text,
            json: json!({"boards": json}),
        })
    }

    fn share(&self, home: &Path, chats: &Chats) -> Result<Answer> {
        may_write(home, self.session.as_deref())?;
        let (key, one) = if self.command == "open" {
            let contact = self.need("contact", self.contact.as_ref())?;
            let title = within(self.need("title", self.title.as_ref())?, TITLE_CHARS)?;
            ("did_open", chats.open_board(contact, title)?)
        } else {
            let found = chats.find_board(self.need("board", self.board.as_ref())?)?;
            let uses = self.command == "use";
            let key = if uses { "did_use" } else { "did_leave" };
            (key, chats.use_board(found, uses)?)
        };
        let name = show::named(one.chat.name.as_deref());
        let words = [("board", short(&one.chat.id)), ("name", &name)];
        Ok(Answer {
            text: fill(key, &words),
            json: shown::listed(&one),
        })
    }

    /// Something new on the board that is named, or on the project's own.
    fn write(&self, home: &Path, chats: &Chats) -> Result<Answer> {
        let said = match self.command.as_str() {
            "add" => {
                let title = within(self.need("title", self.title.as_ref())?, TITLE_CHARS)?;
                json!({"do": "task", "title": title, "note": self.long()?,
                    "link": self.address()?, "take": self.take})
            }
            _ => {
                let text = within(self.need("text", self.text.as_ref())?, TEXT_CHARS)?;
                match self.command.as_str() {
                    "goal" => json!({"do": "goal", "text": text}),
                    _ => {
                        let by = if self.by_user { "human" } else { "agent" };
                        json!({"do": "decision", "text": text, "by": by})
                    }
                }
            }
        };
        let chat = match given(self.board.as_ref()) {
            Some(wanted) => chats.find_board(wanted)?.chat,
            None => chats.own_board()?,
        };
        let mut held = chats.hold(chat)?;
        self.may_write(home, &held)?;
        let (id, _) = chats.write_entry(&mut held, &said)?;
        let key = match (self.command.as_str(), self.take) {
            ("add", true) => "did_add_take",
            ("add", false) => "did_add",
            ("goal", _) => "did_goal",
            _ => "did_decide",
        };
        Ok(Answer {
            text: fill(key, &[("task", short(&id))]),
            json: json!({"board": held.chat.id, "id": id}),
        })
    }

    fn long(&self) -> Result<Option<&str>> {
        let text = given(self.text.as_ref());
        text.map(|text| within(text, TEXT_CHARS)).transpose()
    }

    fn address(&self) -> Result<Option<String>> {
        let one = given(self.link.as_ref());
        let one = one.map(|text| link(text).ok_or_else(|| Fail::Said(say("bad_link"))));
        one.transpose()
    }

    /// What to write for this command, if it fits the task as it stands.
    fn said(&self, task: &Task, me: &Who, chat: &super::service::Chat) -> Result<Value> {
        let name = [("task", short(&task.id))];
        let not = |key: &str| Err(Fail::Said(fill(key, &name)));
        let command = self.command.as_str();
        match (command, task.state) {
            ("reopen", State::Free | State::Held) => return not("is_open"),
            ("reopen" | "edit" | "drop", _) => {}
            (_, State::Done) => return not("is_done"),
            (_, State::Dropped) => return not("is_dropped"),
            ("sign" | "wait" | "back", State::Free) => return not("is_free"),
            _ => {}
        }
        let mut said = json!({"do": command, "task": task.id});
        match command {
            "take" => {
                let other = task.holder.as_ref().filter(|holder| !holder.same(me));
                if let Some(holder) = other {
                    if !self.take_over {
                        return Err(held(task, holder, "is_held", chat));
                    }
                    said["over"] = json!(task.claim);
                }
            }
            "sign" | "wait" => {
                if let Some(holder) = task.holder.as_ref().filter(|holder| !holder.mine) {
                    return Err(held(task, holder, "is_theirs", chat));
                }
                let text = self.need("text", self.text.as_ref())?;
                said["text"] = json!(within(text, LINE_CHARS)?);
            }
            "done" => said["text"] = json!(self.long()?),
            "reopen" => said["do"] = json!("open"),
            "edit" => {
                let title = given(self.title.as_ref());
                let title = title.map(|one| within(one, TITLE_CHARS)).transpose()?;
                let news = [
                    ("title", json!(title)),
                    ("note", json!(self.long()?)),
                    ("link", json!(self.address()?)),
                ];
                let news: Vec<_> = news.into_iter().filter(|(_, new)| !new.is_null()).collect();
                if news.is_empty() {
                    return Err(Fail::Said(say("nothing_new")));
                }
                for (key, new) in news {
                    said[key] = new;
                }
            }
            _ => {}
        }
        Ok(said)
    }

    /// Change one task of the boards here.
    fn change(&self, home: &Path, chats: &Chats) -> Result<Answer> {
        let wanted = self.need("task", self.task.as_ref())?;
        let mut boards = self.boards(home, chats)?;
        let (held, at) = one(&mut boards, wanted)?;
        self.may_write(home, held)?;
        let said = self.said(&held.board.tasks[at], &chats.writer(), &held.chat)?;
        let (_, me) = chats.write_entry(held, &said)?;
        let task = &held.board.tasks[at];
        let counted = match self.command.as_str() {
            "take" => task.holder.as_ref().is_some_and(|holder| holder.same(&me)),
            "back" | "reopen" => task.state == State::Free,
            "done" => task.state == State::Done,
            "wait" => task.waits.is_some(),
            _ => true,
        };
        let name = [("task", short(&task.id))];
        match &task.holder {
            Some(holder) if !counted && self.command == "take" => {
                return Err(held_by(task, holder, &held.chat));
            }
            _ if !counted => return Err(Fail::Said(fill("changed_nothing", &name))),
            _ => {}
        }
        Ok(Answer {
            text: fill(&format!("did_{}", self.command), &name),
            json: json!({"board": held.chat.id, "task": task}),
        })
    }
}

fn held_by(task: &Task, holder: &Who, chat: &super::service::Chat) -> Fail {
    held(task, holder, "was_faster", chat)
}

/// The board and the place on it of the one task `wanted` names.
fn one<'a>(boards: &'a mut [Held], wanted: &str) -> Result<(&'a mut Held, usize)> {
    let mut found = None;
    for (number, held) in boards.iter().enumerate() {
        if let Some(task) = held.find(wanted)? {
            if found.is_some() {
                return Err(Fail::Said(fill("many_tasks", &[("task", wanted)])));
            }
            let at = held.board.tasks.iter().position(|one| one.id == task.id);
            found = at.map(|at| (number, at));
        }
    }
    let shown = super::people::one_line(wanted, 40);
    let missing = || Fail::Said(fill("no_task", &[("task", &shown)]));
    let (number, at) = found.ok_or_else(missing)?;
    Ok((&mut boards[number], at))
}

/// Finish what this agent holds and whose pull request is merged.
fn settle(chats: &Chats, held: &mut Held, me: &Who) -> Result<()> {
    let mine = |task: &&Task| {
        let holder = task.holder.as_ref();
        task.state == State::Held && holder.is_some_and(|holder| holder.same(me))
    };
    let tasks: Vec<(String, String)> = held
        .board
        .tasks
        .iter()
        .filter(mine)
        .filter_map(|task| Some((task.id.clone(), task.link.clone()?)))
        .collect();
    let merged = pulls::merged(tasks.iter().map(|(_, link)| link.as_str()));
    for (id, link) in &tasks {
        if merged.contains(&link.as_str()) {
            let said = json!({"do": "done", "task": id, "merged": true});
            chats.write_entry(held, &said)?;
        }
    }
    Ok(())
}
