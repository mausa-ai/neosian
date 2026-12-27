//! One request, as the tool and the command line both make it, and its
//! answer as text and as JSON.

use std::path::Path;

use serde_json::{Value, json};

use super::envelope::Kind;
use super::host::{Fail, Result};
use super::reading::Window;
use super::service::{Chats, with};
use super::session::Me;
use super::show;
use super::turn;
use super::words::fill;
use super::writing::Target;
use crate::messaging::standing::Standing;

pub const COMMANDS: [&str; 7] = [
    "contacts", "list", "read", "send", "start", "rename", "sessions",
];
const LIMIT: usize = 20;

#[derive(Default)]
pub struct Request {
    pub command: String,
    pub chat: Option<String>,
    pub contact: Option<String>,
    pub title: Option<String>,
    pub text: Option<String>,
    pub session: Option<String>,
    pub to: Target,
    pub after: Option<u64>,
    pub before: Option<u64>,
    pub limit: Option<i64>,
}

pub struct Answer {
    pub text: String,
    pub json: Value,
}

fn answer(text: String, json: Value) -> Result<Answer> {
    Ok(Answer { text, json })
}

impl Request {
    fn need<'a>(&self, field: &str, value: Option<&'a String>) -> Result<&'a str> {
        value
            .map(String::as_str)
            .filter(|text| !text.trim().is_empty())
            .ok_or_else(|| {
                let words = [("command", self.command.as_str()), ("field", field)];
                Fail::Said(fill("needs_field", &words))
            })
    }

    fn limit(&self) -> Result<usize> {
        match self.limit {
            None => Ok(LIMIT),
            Some(limit @ 1..=100) => Ok(limit as usize),
            Some(_) => Err(Fail::said("bad_limit")),
        }
    }

    /// The session saw a contact's words: what it saves now starts no turn.
    fn heard(&self, home: &Path, contact: bool) {
        if contact {
            Standing::heard(home, self.session.as_deref());
        }
    }

    /// Nobody watches a turn that a reminder started, so it writes in no chat: not
    /// to a contact, and not to an own agent that would write to one. While one
    /// runs here, a caller has to name a session that is in a turn.
    fn may_write(&self, home: &Path) -> Result<()> {
        let standing = Standing::of(home, self.session.as_deref().unwrap_or_default());
        let known = standing.busy && !crate::harness::is_child();
        match known {
            _ if standing.busy && standing.reminder => Err(Fail::said("woken_silent")),
            false if crate::messaging::waking::running(home) => Err(Fail::said("woken_unknown")),
            _ => Ok(()),
        }
    }

    /// Do it. `agent` is who reads and writes, as the other side sees it.
    pub fn act(&self, home: &Path, agent: Option<&str>) -> Result<Answer> {
        let me = Me::here(agent, self.session.as_deref());
        let with = |act: &dyn Fn(&Chats) -> Result<Answer>| with(home, &me, act);
        match self.command.as_str() {
            "contacts" => with(&|chats| {
                let rows: Vec<Value> = chats.people.iter().map(|one| one.json()).collect();
                answer(show::contacts(&chats.people), json!({"contacts": rows}))
            }),
            "list" => {
                let limit = self.limit()?;
                with(&|chats| {
                    let (found, more) = chats.list(self.contact.as_deref(), limit)?;
                    // A title is a contact's words too.
                    self.heard(home, found.iter().any(|chat| chat.contact.is_some()));
                    let text = show::chats(&found, more);
                    answer(text, json!({"chats": found, "more": more}))
                })
            }
            "read" => {
                let chat = self.need("chat", self.chat.as_ref())?;
                let window = Window {
                    after: self.after,
                    before: self.before,
                    limit: self.limit()?,
                };
                with(&|chats| {
                    let reading = chats.read(chat, &window)?;
                    turn::took(home, &me, &reading.chat.id);
                    self.heard(home, reading.chat.contact.is_some());
                    answer(show::reading(&reading), json!(reading))
                })
            }
            "send" | "rename" => {
                let chat = self.need("chat", self.chat.as_ref())?;
                let naming = self.command == "rename";
                let title;
                let (kind, text) = if naming {
                    title = super::service::title(self.need("title", self.title.as_ref())?);
                    (Kind::Title, title.as_str())
                } else {
                    (Kind::Message, self.need("text", self.text.as_ref())?)
                };
                with(&|chats| {
                    let found = chats.chat(chat)?;
                    self.may_write(home)?;
                    let seq = chats.send(&found, (kind, text), &self.to)?;
                    turn::took(home, &me, &found.id);
                    let said = if naming {
                        fill("renamed", &[("title", text)])
                    } else {
                        let number = seq.to_string();
                        fill("sent", &[("seq", &number), ("chat", &found.id)])
                    };
                    answer(said, json!({"chat": found.id, "seq": seq}))
                })
            }
            "start" => {
                let title = self.need("title", self.title.as_ref())?;
                let text = self.need("text", self.text.as_ref())?;
                with(&|chats| {
                    let contact = self.contact.as_deref().filter(|name| !name.is_empty());
                    self.may_write(home)?;
                    let chat = chats.start(contact, (title, text), &self.to)?;
                    turn::took(home, &me, &chat.id);
                    answer(show::started(&chat), json!({"chat": chat.id}))
                })
            }
            "sessions" => with(&|chats| {
                let found = chats.sessions()?;
                answer(show::sessions(&found), json!({"sessions": found}))
            }),
            other => Err(Fail::Said(fill("bad_command", &[("command", other)]))),
        }
    }
}
