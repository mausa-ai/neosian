//! Asking and answering. The host knows who asked whom and where a question
//! is, and nothing of what is asked: that is in the encrypted message.

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::calling::Aim;
use super::host::{Fail, Result};
use super::question::{Answered, Asked, By, Via};
use super::service::{Chat, Chats, Id, Message, StoredMessage, chat_id};
use super::words::fill;
use super::writing::{Said, Sent, Target};

/// Where a question is.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct State {
    pub seq: u64,
    /// `open`, `passed_on` to the person, `answered` or `taken_back`; `none`
    /// where the host knows of no question.
    pub state: String,
    /// Whether whoever reads asked it, and whether it is for them. Both are
    /// true in a terminal, where a person stands for all their agents.
    pub yours: bool,
    pub for_you: bool,
    /// Since when the agent waits for its person.
    pub passed_at: Option<String>,
    pub closed_at: Option<String>,
    pub answer_seq: Option<u64>,
}

impl State {
    /// The message says that it asks, and the host knows of no question.
    fn none(seq: u64) -> Self {
        Self {
            seq,
            state: "none".into(),
            yours: false,
            for_you: false,
            passed_at: None,
            closed_at: None,
            answer_seq: None,
        }
    }
}

/// An open question, with the chat it is in.
#[derive(Serialize)]
pub struct Open {
    pub chat: String,
    /// The other person's account; null between the person's own agents.
    pub contact: Option<String>,
    pub name: Option<String>,
    pub message: Message,
}

/// What waits for an answer from here, and what was asked from here.
#[derive(Serialize)]
pub struct Questions {
    pub waiting: Vec<Open>,
    pub asked: Vec<Open>,
}

/// An answer before it is sent.
pub struct Reply<'a> {
    /// The number of an option, counted from 1.
    pub option: Option<u64>,
    pub text: Option<&'a str>,
    pub by: By,
    pub via: Via,
}

impl Chats {
    pub fn ask(&self, chat: &Chat, asked: &Asked, to: &Target, aim: &Aim) -> Result<Sent> {
        self.send(chat, &Said::Question(asked), to, aim)
            .map_err(|fail| match fail.code() {
                "chat_question_for_one" => Fail::said("one_asked"),
                _ => fail,
            })
    }

    /// Answer question `seq`, and wake the agent that asked it.
    pub fn answer(&self, chat: &Chat, seq: u64, reply: &Reply) -> Result<Sent> {
        let number = seq.to_string();
        let found = self.message(chat, seq)?.filter(|one| one.verified);
        let missing = || Fail::Said(fill("bad_question", &[("seq", &number)]));
        let message = found.ok_or_else(missing)?;
        let question = message.id.clone().ok_or_else(missing)?;
        let (option, text) = match (reply.option, reply.text, &message.question) {
            (Some(number), None, Some(asked)) => {
                let (at, label) = asked.option(number)?;
                (Some(at), label)
            }
            (Some(_), None, None) => return Err(missing()),
            (None, Some(text), _) => (None, text),
            _ => return Err(Fail::said("one_answer")),
        };
        let answered = Answered {
            question,
            option,
            by: reply.by,
            via: reply.via,
        };
        let aim = Aim {
            to: None,
            reply_to: Some(seq),
            answer_needed: true,
        };
        self.send(
            chat,
            &Said::Answer(seq, &answered, text),
            &Target::default(),
            &aim,
        )
    }

    /// `pass-on` says that the agent asks its person, `take-back` that no
    /// answer is needed any more.
    pub fn move_question(&self, chat: &str, seq: u64, how: &str) -> Result<State> {
        let path = format!("chats/{}/questions/{seq}/{how}", chat_id(chat)?);
        self.host
            .post(&self.me.asking(&self.host.names, &path), &json!({}))
    }

    /// Note at each question of a page where it is. A host that cannot say so
    /// does not keep anyone from reading.
    pub(super) fn states(&self, chat: &Chat, messages: &mut [Message]) {
        #[derive(Deserialize)]
        struct Found {
            questions: Vec<State>,
        }
        let about = |one: &Message| one.question.is_some() || one.answer.is_some();
        if !messages.iter().any(about) {
            return;
        }
        let path = format!("chats/{}/questions", chat.id);
        let Ok(found) = self
            .host
            .get::<Found>(&self.me.asking(&self.host.names, &path))
        else {
            return;
        };
        let states = &found.questions;
        // The host shows the latest hundred.
        let all = states.len() < 100;
        for message in messages.iter_mut().filter(|one| about(one)) {
            let closed = states
                .iter()
                .find(|one| one.answer_seq == Some(message.seq));
            message.closes = closed.map(|one| one.seq);
            if message.question.is_some() {
                let state = states.iter().find(|one| one.seq == message.seq).cloned();
                message.state = state.or_else(|| all.then(|| State::none(message.seq)));
            }
        }
    }

    pub fn questions(&self) -> Result<Questions> {
        #[derive(Deserialize)]
        struct One {
            chat_id: Id,
            contact_id: Option<Id>,
            question: State,
            message: StoredMessage,
        }
        #[derive(Deserialize)]
        struct Found {
            waiting: Vec<One>,
            asked: Vec<One>,
        }
        let found: Found = self
            .host
            .get(&self.me.asking(&self.host.names, "questions"))?;
        let open = |one: One| {
            let (chat, contact) = (one.chat_id.0, one.contact_id.map(|id| id.0));
            let (mut message, _) = self.opened(&chat, contact.as_deref(), &one.message);
            if !message.verified || message.title {
                return None;
            }
            message.state = Some(one.question);
            let person = contact.as_deref().and_then(|id| self.person(id));
            Some(Open {
                name: person.and_then(|person| person.name.clone()),
                chat,
                contact,
                message,
            })
        };
        Ok(Questions {
            waiting: found.waiting.into_iter().filter_map(open).collect(),
            asked: found.asked.into_iter().filter_map(open).collect(),
        })
    }
}
