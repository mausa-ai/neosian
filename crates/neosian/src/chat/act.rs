//! One request, as the tool and the command line both make it, and its
//! answer as text and as JSON.

use std::path::Path;

use serde_json::{Value, json};

use super::act_pictures::{Pictured, Seen, may_send};
use super::act_questions::Asking;
use super::calling::Aim;
use super::cards::Change;
use super::host::{Fail, Result};
use super::pictures;
use super::reading::Window;
use super::service::{Chats, SECONDS, with, within};
use super::session::Me;
use super::show;
use super::turn;
use super::words::{fill, say};
use super::writing::{Said, Target};
use crate::messaging::standing::Standing;

pub const COMMANDS: [&str; 16] = [
    "contacts",
    "list",
    "read",
    "send",
    "show",
    "look",
    "start",
    "rename",
    "sessions",
    "card",
    "choice",
    "ask",
    "answer",
    "pass_on",
    "take_back",
    "questions",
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
    /// The one session, or kind of session, of the person's own to reach.
    pub target: Target,
    pub to: Option<String>,
    pub reply_to: Option<u64>,
    /// An agent has to say it with each message; a person's asks for one.
    pub answer_needed: Option<bool>,
    pub change: Change,
    pub asking: Asking,
    pub pictured: Pictured,
    pub after: Option<u64>,
    pub before: Option<u64>,
    pub limit: Option<i64>,
}

pub struct Answer {
    pub text: String,
    pub json: Value,
    /// The picture that was looked at.
    pub seen: Option<Seen>,
}

fn answer(text: String, json: Value) -> Result<Answer> {
    Ok(Answer::new(text, json))
}

/// The session saw a contact's words: what it saves now starts no turn.
pub(super) fn heard(home: &Path, session: Option<&str>, contact: bool) {
    if contact {
        Standing::heard(home, session);
    }
}

/// Nobody watches a turn that a reminder started, so it writes in no chat: not
/// to a contact, and not to an own agent that would write to one. While one
/// runs here nobody else writes either: the names of the other sessions are no
/// secret, so the caller could be the one in it. Until its reminder is done, a
/// caller has to name a session that is in a turn.
pub(super) fn may_write(home: &Path, session: Option<&str>) -> Result<()> {
    let standing = Standing::of(home, session.unwrap_or_default());
    let known = standing.busy && !crate::harness::is_child();
    match known {
        _ if standing.busy && standing.reminder => Err(Fail::said("woken_silent")),
        _ if Standing::woken(home) => Err(Fail::said("woken_elsewhere")),
        false if crate::messaging::waking::running(home) => Err(Fail::said("woken_unknown")),
        _ => Ok(()),
    }
}

impl Request {
    pub(super) fn need<'a>(&self, field: &str, value: Option<&'a String>) -> Result<&'a str> {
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

    fn aim(&self) -> Result<Aim> {
        Ok(Aim {
            to: self.to.clone().filter(|to| !to.trim().is_empty()),
            reply_to: self.reply_to,
            answer_needed: self
                .answer_needed
                .ok_or_else(|| Fail::said("needs_answer_needed"))?,
        })
    }

    pub(super) fn heard(&self, home: &Path, contact: bool) {
        heard(home, self.session.as_deref(), contact);
    }

    pub(super) fn may_write(&self, home: &Path) -> Result<()> {
        may_write(home, self.session.as_deref())
    }

    /// Do it. `agent` is who reads and writes, as the other side sees it.
    pub fn act(&self, home: &Path, agent: Option<&str>) -> Result<Answer> {
        if !["send", "show", "choice"].contains(&self.command.as_str()) {
            self.ready()?; // Pictures with anything else are refused.
        }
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
                let said = if naming {
                    title = super::service::title(self.need("title", self.title.as_ref())?);
                    Said::Title(&title)
                } else {
                    Said::Text(self.need("text", self.text.as_ref())?, &[])
                };
                let aim = if naming { Aim::default() } else { self.aim()? };
                // They are read before anything is asked of the host.
                let (ready, _) = self.ready()?;
                let seconds = match ready.is_empty() {
                    true => SECONDS,
                    false => super::act_pictures::SECONDS,
                };
                within(home, &me, seconds, |chats| {
                    let found = chats.chat(chat)?;
                    may_send(home, self, &found)?;
                    let pictures = match found.title {
                        Some(_) => chats.upload(&found.id, &ready)?,
                        None => Vec::new(), // It is refused below.
                    };
                    let said = match said {
                        Said::Text(text, _) => Said::Text(text, &pictures),
                        _ => said,
                    };
                    let sent = chats.send(&found, &said, &self.target, &aim)?;
                    turn::took(home, &me, &found.id);
                    let mut said = if let Said::Title(title) = &said {
                        vec![fill("renamed", &[("title", title)])]
                    } else {
                        let number = sent.seq.to_string();
                        vec![fill("sent", &[("seq", &number), ("chat", &found.id)])]
                    };
                    if !pictures.is_empty() {
                        let sent = pictures::sent(&pictures);
                        said.push(fill("sent_pictures", &[("pictures", &sent)]));
                    }
                    said.extend(chats.told(&sent.heard));
                    if !naming && !aim.answer_needed {
                        said.push(say("heard_none"));
                    }
                    let json = json!({"chat": found.id, "seq": sent.seq, "heard": sent.heard});
                    answer(said.join("\n"), json)
                })
            }
            "show" | "look" => self.act_on_pictures(home, &me),
            "start" => {
                let title = self.need("title", self.title.as_ref())?;
                let text = self.need("text", self.text.as_ref())?;
                let aim = self.aim()?;
                with(&|chats| {
                    let contact = self.contact.as_deref().filter(|name| !name.is_empty());
                    self.may_write(home)?;
                    let chat = chats.start(contact, (title, text), &self.target, &aim)?;
                    turn::took(home, &me, &chat.id);
                    answer(show::started(&chat), json!({"chat": chat.id}))
                })
            }
            "card" => with(&|chats| {
                let changed;
                let own = match chats.card() {
                    Some(own) if self.change.is_empty() => own,
                    None if self.change.is_empty() && me.place().is_none() => {
                        return Err(Fail::said("no_agent"));
                    }
                    _ => {
                        self.may_write(home)?;
                        changed = chats.change_card(&self.change)?;
                        &changed
                    }
                };
                let text = show::card(own, self.change.is_empty());
                answer(text, json!({"card": own.card, "places": own.places}))
            }),
            "sessions" => with(&|chats| {
                let found = chats.sessions()?;
                let text = show::sessions(&found, &chats.cards);
                answer(text, json!({"sessions": found}))
            }),
            _ => self.act_on_questions(home, &me),
        }
    }
}
