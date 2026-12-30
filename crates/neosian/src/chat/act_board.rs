//! One request about boards, as the tool makes it: what it writes fits the
//! task as it stands, and afterwards the board says whether it counted.

use std::path::Path;

use serde_json::{Value, json};

use super::act::{Answer, heard, may_write};
use super::board::{LINE_CHARS, State, TEXT_CHARS, TITLE_CHARS, Task, Who, link};
use super::boards::{Held, Listed, find_task, short};
use super::host::{Fail, Result};
use super::pulls;
use super::service::{Chat, Chats, with};
use super::session::Me;
use super::show;
use super::show_board as shown;
use super::words::board::{fill, say};

pub const COMMANDS: [&str; 17] = [
    "show", "add", "take", "sign", "wait", "done", "back", "edit", "drop", "reopen", "goal",
    "decide", "boards", "create", "attach", "use", "leave",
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
    pub finishes: bool,
    /// The beginning of the ID of the task it comes after.
    pub after: Option<String>,
    /// The ID of the chat that a board is for.
    pub chat: Option<String>,
    /// What `attach` answered to be repeated.
    pub confirm: Option<String>,
    pub take: bool,
    pub take_over: bool,
    pub by_user: bool,
    pub session: Option<String>,
}

pub(super) fn given(value: Option<&String>) -> Option<&str> {
    value
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
}

/// A text that is kept whole, or the request is refused.
pub(super) fn within(text: &str, most: usize) -> Result<&str> {
    if text.chars().count() > most {
        let most = most.to_string();
        return Err(Fail::Said(fill("too_long", &[("most", &most)])));
    }
    Ok(text)
}

/// Somebody else has the task: `key` says it.
fn held(task: &Task, me: &Who, key: &str, on: &Held) -> Fail {
    let holder = task.holder.as_ref();
    let who = holder.map(|holder| shown::holder(holder, me, &on.chat));
    let who = who.unwrap_or_default();
    let since = task.since.as_deref().filter(|_| !shown::untimed(on, task));
    let since = since.map(|at| fill("since", &[("at", &show::at(at))]));
    let words = [
        ("task", short(&task.id)),
        ("who", &who),
        ("since", &since.unwrap_or_default()),
    ];
    Fail::Said(fill(key, &words))
}

/// The board that a new entry is for when none is named: what a contact reads
/// is written there only on purpose.
fn only(mut boards: Vec<Listed>) -> Result<Listed> {
    let own = boards
        .iter()
        .filter(|one| one.chat.contact.is_none())
        .count();
    if own == 1 {
        // The person's own ones come first.
        return Ok(boards.swap_remove(0));
    }
    let ids: Vec<&str> = boards.iter().map(|one| short(&one.chat.id)).collect();
    Err(Fail::Said(match boards.is_empty() {
        true => say("nothing_here"),
        false => fill("which_board", &[("boards", &ids.join(", "))]),
    }))
}

/// The answer, and on a shared board who reads there what was written.
pub(super) fn read_by(chat: &Chat, text: String) -> String {
    match chat.contact {
        None => text,
        Some(_) => {
            let name = show::named(chat.name.as_deref());
            format!("{text} {}", fill("readers", &[("name", &name)]))
        }
    }
}

impl Request {
    pub(super) fn need<'a>(&self, field: &str, value: Option<&'a String>) -> Result<&'a str> {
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
                    seen: None,
                })
            }
            "show" => self.show(home, chats),
            "create" | "use" | "leave" => self.place(home, chats),
            "attach" => self.attach(home, chats),
            "add" | "goal" | "decide" => self.write(home, chats),
            other if COMMANDS.contains(&other) => self.change(home, chats),
            other => Err(Fail::Said(fill("bad_command", &[("command", other)]))),
        })
    }

    pub(super) fn heard(&self, home: &Path, contact: bool) {
        heard(home, self.session.as_deref(), contact);
    }

    /// On a shared board nobody writes in a turn that nobody watches, and on
    /// one that went on elsewhere nobody at all.
    pub(super) fn may_write(&self, home: &Path, held: &Held) -> Result<()> {
        if let Some(new) = &held.goes_on {
            return Err(Fail::Said(fill("went_on", &[("board", short(new))])));
        }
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
        let held: Result<Vec<Held>> = found.into_iter().map(|one| chats.hold(one)).collect();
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
            let (board, at) = find_task(&boards, wanted)?;
            let (held, task) = (&boards[board], &boards[board].board.tasks[at]);
            return Ok(Answer {
                text: shown::task(held, task, &me),
                json: json!({"board": held.chat.id, "task": shown::row(held, task)}),
                seen: None,
            });
        }
        for held in &mut boards {
            // Nothing is lost when this does not work: the next look does it.
            if me.card.is_some() && self.may_write(home, held).is_ok() {
                let _ = settle(chats, held);
            }
        }
        let parts = boards.iter().map(|one| shown::board(one, &me, false));
        let parts: Vec<String> = parts.collect();
        let text = match parts.is_empty() {
            true => say("nothing_here"),
            false => parts.join("\n\n"),
        };
        let json: Vec<Value> = boards.iter().map(shown::held).collect();
        Ok(Answer {
            text,
            json: json!({"boards": json}),
            seen: None,
        })
    }

    /// Something new on the board that is named, or on the only own one here.
    fn write(&self, home: &Path, chats: &Chats) -> Result<Answer> {
        let mut said = match self.command.as_str() {
            "add" => {
                let title = within(self.need("title", self.title.as_ref())?, TITLE_CHARS)?;
                json!({"do": "task", "title": title, "note": self.long()?,
                    "link": self.address()?, "finishes": self.finishes, "take": self.take})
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
        let one = match given(self.board.as_ref()) {
            Some(wanted) => chats.find_board(wanted)?,
            None => only(chats.boards_here()?)?,
        };
        let mut held = chats.hold(one)?;
        self.may_write(home, &held)?;
        if self.command == "add"
            && let Some(after) = self.after(&held)?
        {
            said["after"] = after;
        }
        let (id, _) = chats.write_entry(&mut held, &said)?;
        let key = match (self.command.as_str(), self.take) {
            ("add", true) => "did_add_take",
            ("add", false) => "did_add",
            ("goal", _) => "did_goal",
            _ => "did_decide",
        };
        Ok(Answer {
            text: read_by(&held.chat, fill(key, &[("task", short(&id))])),
            json: json!({"board": held.chat.id, "id": id}),
            seen: None,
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

    /// The task on the same board that this one comes after; `none` for none.
    fn after(&self, held: &Held) -> Result<Option<Value>> {
        let Some(wanted) = given(self.after.as_ref()) else {
            return Ok(None);
        };
        if wanted.eq_ignore_ascii_case("none") {
            return Ok(Some(Value::Null));
        }
        let (_, at) = find_task(std::slice::from_ref(held), wanted)?;
        Ok(Some(json!(held.board.tasks[at].id)))
    }

    /// What to write for this command, if it fits the task as it stands.
    fn said(&self, on: &Held, task: &Task, me: &Who) -> Result<Value> {
        let after = self.after(on)?;
        if after.as_ref() == Some(&json!(task.id)) {
            return Err(Fail::Said(say("after_itself")));
        }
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
        let other = task.state == State::Held && !task.is_of(me);
        match command {
            "take" | "back" => {
                if other && !self.take_over {
                    return Err(held(task, me, "is_held", on));
                }
                // It counts for the holder this look saw, and no later one.
                said["over"] = json!(task.claim);
            }
            "sign" | "wait" => {
                if other {
                    return Err(held(task, me, "is_theirs", on));
                }
                let after = after.filter(|after| command == "wait" && !after.is_null());
                let text = match (given(self.text.as_ref()), &after) {
                    (None, Some(_)) => None,
                    _ => Some(self.need("text", self.text.as_ref())?),
                };
                said["text"] = json!(text.map(|text| within(text, LINE_CHARS)).transpose()?);
                said["after"] = json!(after);
            }
            "done" => said["text"] = json!(self.long()?),
            "reopen" => said["do"] = json!("open"),
            "edit" => {
                let title = given(self.title.as_ref());
                let title = title.map(|one| within(one, TITLE_CHARS)).transpose()?;
                let kept = match &task.link {
                    Some(link) if self.finishes && self.link.is_none() => {
                        // Whoever writes a link has it looked up from here.
                        if !link.by.mine {
                            return not("their_link");
                        }
                        Some(link.address.clone())
                    }
                    _ => None,
                };
                let address = self.address()?.or(kept);
                let finishes = address.as_ref().map(|_| self.finishes);
                let news = [
                    ("title", json!(title)),
                    ("note", json!(self.long()?)),
                    ("link", json!(address)),
                    ("finishes", json!(finishes)),
                ];
                let news = news.into_iter().filter(|(_, new)| !new.is_null());
                let news: Vec<_> = news.chain(after.map(|new| ("after", new))).collect();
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
        let (board, at) = find_task(&boards, wanted)?;
        let held_here = &mut boards[board];
        self.may_write(home, held_here)?;
        let said = self.said(held_here, &held_here.board.tasks[at], &chats.writer())?;
        let (_, me) = chats.write_entry(held_here, &said)?;
        let task = &held_here.board.tasks[at];
        let counted = match self.command.as_str() {
            "take" | "sign" | "wait" => task.is_of(&me),
            "back" | "reopen" => task.state == State::Free,
            "done" => task.state == State::Done,
            "drop" => task.state == State::Dropped,
            _ => true,
        };
        let name = [("task", short(&task.id))];
        if !counted {
            return Err(match (task.state, self.command.as_str()) {
                (State::Held, "take" | "sign" | "wait" | "back") => {
                    held(task, &me, "was_faster", held_here)
                }
                _ => Fail::Said(fill("changed_nothing", &name)),
            });
        }
        Ok(Answer {
            text: read_by(
                &held_here.chat,
                fill(&format!("did_{}", self.command), &name),
            ),
            json: json!({"board": held_here.chat.id, "task": shown::row(held_here, task)}),
            seen: None,
        })
    }
}

/// Write down which pull requests of open tasks are merged. Only links from this
/// side are looked up: the answer would tell the other side about a repository
/// that it may not see.
fn settle(chats: &Chats, held: &mut Held) -> Result<()> {
    let open = held.board.tasks.iter().filter(|task| task.is_open());
    let links = open.filter_map(|task| Some((task.id.clone(), task.link.clone()?)));
    let links = links.filter(|(_, link)| link.by.mine && link.merged.is_none());
    let links: Vec<(String, String)> = links.map(|(id, link)| (id, link.address)).collect();
    let merged = pulls::merged(links.iter().map(|(_, link)| link.as_str()));
    for (id, link) in &links {
        if merged.contains(&link.as_str()) {
            let said = json!({"do": "merged", "task": id, "link": link});
            chats.write_entry(held, &said)?;
        }
    }
    Ok(())
}
