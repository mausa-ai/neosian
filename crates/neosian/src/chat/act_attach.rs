//! Requests that make a board, say who uses it, or bring it to a chat.

use std::path::Path;

use serde_json::json;

use super::act::{Answer, may_write};
use super::act_board::{Request, given, read_by, within};
use super::board::TITLE_CHARS;
use super::boards::{Listed, short};
use super::host::{Fail, Result};
use super::service::{Chat, Chats};
use super::show;
use super::show_board as shown;
use super::words::board::{fill, say};
use crate::messaging::standing::{Began, Standing};

impl Request {
    /// Make a board, or say whether the project here uses one.
    pub(super) fn place(&self, home: &Path, chats: &Chats) -> Result<Answer> {
        let (key, one) = if self.command == "create" {
            let title = within(self.need("title", self.title.as_ref())?, TITLE_CHARS)?;
            let chat = given(self.chat.as_ref());
            let chat = chat.map(|id| self.open_chat(home, chats, id)).transpose()?;
            ("did_create", chats.create_board(title, chat.as_ref())?)
        } else {
            let found = chats.find_board(self.need("board", self.board.as_ref())?)?;
            let uses = self.command == "use";
            if let Some(new) = found.goes_on.as_deref().filter(|_| uses) {
                return Err(Fail::Said(fill("went_on", &[("board", short(new))])));
            }
            let key = if uses { "did_use" } else { "did_leave" };
            (key, chats.use_board(found, uses)?)
        };
        let text = fill(key, &[("board", short(&one.chat.id))]);
        let text = match self.command.as_str() {
            "create" => read_by(&one.chat, text),
            _ => text,
        };
        Ok(Answer {
            text,
            json: shown::listed(&one),
            seen: None,
        })
    }

    /// The chat that a board is for, where one can be put into it now.
    fn open_chat(&self, home: &Path, chats: &Chats, id: &str) -> Result<Chat> {
        let chat = chats.chat(id)?;
        if chat.title.is_none() {
            return Err(Fail::said("bad_title"));
        }
        self.heard(home, chat.contact.is_some());
        if let Some(board) = &chat.board {
            return Err(Fail::Said(fill("has_board", &[("board", short(board))])));
        }
        if chat.contact.is_some() {
            may_write(home, self.session.as_deref())?;
        }
        Ok(chat)
    }

    /// Put a board into a chat. What a contact has not seen is shown to the
    /// agent first, and goes out only in a turn that the person started.
    pub(super) fn attach(&self, home: &Path, chats: &Chats) -> Result<Answer> {
        let one = chats.find_board(self.need("board", self.board.as_ref())?)?;
        let chat = self.need("chat", self.chat.as_ref())?;
        let chat = self.open_chat(home, chats, chat)?;
        let attached = |one: &Listed| Answer {
            text: read_by(
                &one.chat,
                fill("did_attach", &[("board", short(&one.chat.id))]),
            ),
            json: shown::listed(one),
            seen: None,
        };
        if one.chat.contact == chat.contact {
            return Ok(attached(&chats.move_board(&one.chat, &chat)?));
        }
        if one.chat.contact.is_some() {
            return Err(Fail::Said(say("other_people")));
        }
        if one.chat.title.is_none() {
            return Err(Fail::said("bad_title"));
        }
        let name = show::named(chat.name.as_deref());
        let why = match Standing::began(home, self.need("session", self.session.as_ref())?) {
            Began::Person => None,
            Began::Else => Some("not_typed"),
            Began::Unsure => Some("typed_unsure"),
        };
        if let Some(why) = why {
            return Err(Fail::Said(fill(why, &[("name", &name)])));
        }
        let held = chats.hold(one)?;
        self.may_write(home, &held)?;
        let brought = held.brought();
        let mark = brought.mark(&chat.id);
        if given(self.confirm.as_ref()) == Some(&mark) {
            // Read again: the note it changes is the one it has now.
            let one = chats.find_board(&held.chat.id)?;
            return Ok(attached(&chats.bring_board(&one, &brought, &chat)?));
        }
        let me = chats.writer();
        let left = brought.left.to_string();
        let words = [
            ("name", &*name),
            ("chat", &chat.id),
            ("left", &left),
            ("mark", &mark),
        ];
        let page = brought.shown(&held, &chat, &me);
        Ok(Answer {
            text: format!(
                "{}\n\n{}",
                fill("attach_first", &words),
                shown::board(&page, &me, true)
            ),
            json: json!({"attached": false, "confirm": mark, "board": shown::held(&page)}),
            seen: None,
        })
    }
}
