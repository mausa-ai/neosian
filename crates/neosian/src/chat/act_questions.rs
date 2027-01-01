//! The requests about questions, as the tool and the command line make them.

use std::path::Path;

use serde_json::{Value, json};

use super::act::{Answer, Request};
use super::asking::{Open, Reply};
use super::calling::Aim;
use super::host::{Fail, Result};
use super::question::{Asked, By, Via};
use super::service::with;
use super::session::Me;
use super::words::{fill, say};
use super::{show_questions, turn};

/// What a request about questions holds beside the other fields.
#[derive(Default)]
pub struct Asking {
    /// The answers to choose from, each a label and after ` | ` what it means.
    pub options: Vec<String>,
    /// The one that whoever asks would take, counted from 1.
    pub recommended: Option<u64>,
    /// Of a choice for the person: the agent goes on with that one meanwhile.
    pub go_on: Option<bool>,
    /// The number of the question in its chat.
    pub question: Option<u64>,
    /// The chosen option, counted from 1.
    pub option: Option<u64>,
    /// The person decided, and the agent passes it on.
    pub by_user: bool,
}

impl Request {
    fn number(&self) -> Result<u64> {
        let words = [("command", self.command.as_str()), ("field", "question")];
        let missing = || Fail::Said(fill("needs_field", &words));
        self.asking.question.ok_or_else(missing)
    }

    /// Do it, for a command that `act` does not know.
    pub(super) fn act_on_questions(&self, home: &Path, me: &Me) -> Result<Answer> {
        if self.command == "questions" {
            return with(home, me, |chats| {
                let found = chats.questions()?;
                let theirs = |one: &Open| one.contact.is_some();
                let contact = found.waiting.iter().chain(&found.asked).any(theirs);
                self.heard(home, contact);
                Ok(Answer {
                    text: show_questions::open(&found),
                    json: json!(found),
                    seen: None,
                })
            });
        }
        if self.command == "choice" {
            return self.choice(home, me);
        }
        let chat = self.need("chat", self.chat.as_ref())?;
        match self.command.as_str() {
            "ask" => self.ask(home, me, chat),
            "answer" => self.answer(home, me, chat),
            "pass_on" => self.moved(home, me, chat, "pass-on"),
            "take_back" => self.moved(home, me, chat, "take-back"),
            other => Err(Fail::Said(fill("bad_command", &[("command", other)]))),
        }
    }

    fn ask(&self, home: &Path, me: &Me, chat: &str) -> Result<Answer> {
        let text = self.need("text", self.text.as_ref())?;
        let asked = Asked::of(text, &self.asking.options, self.asking.recommended)?;
        let aim = Aim {
            to: self.to.clone().filter(|to| !to.trim().is_empty()),
            reply_to: self.reply_to,
            answer_needed: true,
        };
        aim.one()?;
        with(home, me, |chats| {
            let found = chats.chat(chat)?;
            self.may_write(home)?;
            let sent = chats.ask(&found, &asked, &self.target, &aim)?;
            turn::took(home, me, &found.id);
            let number = sent.seq.to_string();
            let mut said = vec![fill("asked", &[("seq", &number), ("chat", &found.id)])];
            said.extend(chats.told(&sent.heard));
            Ok(Answer {
                text: said.join("\n"),
                json: json!({"chat": found.id, "seq": sent.seq, "heard": sent.heard}),
                seen: None,
            })
        })
    }

    fn answer(&self, home: &Path, me: &Me, chat: &str) -> Result<Answer> {
        let question = self.number()?;
        let reply = Reply {
            option: self.asking.option,
            text: self.text.as_deref().filter(|text| !text.trim().is_empty()),
            by: if self.asking.by_user {
                By::Human
            } else {
                By::Agent
            },
            via: Via::Agent,
        };
        with(home, me, |chats| {
            let found = chats.chat(chat)?;
            if found.page {
                // It passes on what its person said, and they said it to this session.
                self.own_page(home)?;
                if !self.asking.by_user {
                    return Err(Fail::said("choice_by_user"));
                }
            }
            self.may_write(home)?;
            let sent = chats.answer(&found, question, &reply)?;
            turn::took(home, me, &found.id);
            let (number, asked) = (sent.seq.to_string(), question.to_string());
            let words = [("seq", &*number), ("question", &asked), ("chat", &found.id)];
            let mut said = vec![fill("answered", &words)];
            said.extend(chats.told(&sent.heard));
            Ok(Answer {
                text: said.join("\n"),
                json: json!({"chat": found.id, "seq": sent.seq, "question": question,
                    "heard": sent.heard}),
                seen: None,
            })
        })
    }

    fn moved(&self, home: &Path, me: &Me, chat: &str, how: &str) -> Result<Answer> {
        let question = self.number()?;
        with(home, me, |chats| {
            self.may_write(home)?;
            let state = chats.move_question(chat, question, how)?;
            let mut json = json!(state);
            json["chat"] = Value::from(chat);
            Ok(Answer {
                text: say(if how == "pass-on" {
                    "passed_on"
                } else {
                    "taken_back"
                }),
                json,
                seen: None,
            })
        })
    }
}
