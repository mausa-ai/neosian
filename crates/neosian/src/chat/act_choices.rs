//! A choice that an agent puts to its own person: a question on the page of its
//! session, which nobody waits for. The person answers in the web app and may
//! change their mind, and the session that asked hears of each answer.

use std::path::Path;

use serde::Deserialize;
use serde_json::json;

use super::act::{Answer, Request};
use super::act_pictures::SECONDS;
use super::asking::State;
use super::envelope::{About, Kind};
use super::host::{Fail, Result};
use super::pictures::Picture;
use super::question::Asked;
use super::service::{Chat, Chats, Message, within};
use super::session::{Me, is_name};
use super::words::{fill, passage};
use super::writing::Sent;
use crate::messaging::standing::Standing;

impl Request {
    /// The session whose page this request writes on. The page is the session's
    /// own: nothing of another one comes between what its person asked and what
    /// it answered.
    pub(super) fn own_page(&self, home: &Path) -> Result<&str> {
        let session = self.need("session", self.session.as_ref())?;
        if !is_name(session) {
            return Err(Fail::Said(fill("bad_name", &[("field", "session")])));
        }
        self.may_write(home)?;
        match Standing::unshown(home, session) {
            Some(why) => Err(Fail::said(why)),
            None => Ok(session),
        }
    }

    pub(super) fn choice(&self, home: &Path, me: &Me) -> Result<Answer> {
        let session = self.own_page(home)?;
        let text = self.need("text", self.text.as_ref())?;
        let asked = Asked::of(text, &self.asking.options, self.asking.recommended)?
            .for_person(self.asking.go_on)?;
        let (ready, _) = self.ready()?;
        if !ready.is_empty() && ready.len() != asked.options.len() {
            return Err(Fail::said("choice_pictures"));
        }
        within(home, me, SECONDS, |chats| {
            let page = chats.page_of(session)?;
            let pictures = chats.upload(&page.id, &ready)?;
            let sent = chats.put(&page, &asked, &pictures)?;
            let taken = asked.goes_on_with();
            let words = [
                ("question", &*sent.seq.to_string()),
                ("chat", &page.id),
                ("option", taken.unwrap_or_default()),
            ];
            let key = match taken {
                Some(_) => "choice_goes_on",
                None => "choice_waits",
            };
            let json = json!({"chat": page.id, "question": sent.seq});
            Ok(Answer::new(passage(key, &words), json))
        })
    }
}

/// An answer of the person, as their agent is told of it.
pub(super) struct Chosen {
    pub(super) text: String,
    /// The message that is read with that.
    pub(super) read: Option<u64>,
}

impl Chats {
    fn put(&self, page: &Chat, asked: &Asked, pictures: &[Picture]) -> Result<Sent> {
        let about = About {
            question: Some(asked.clone()),
            pictures: pictures.to_vec(),
            ..self.about(None, self.signs()?)
        };
        let place = (&*page.id, Kind::Message);
        let envelope = self.envelope(&self.members(None)?, place, &asked.written(), &about)?;
        let ids: Vec<&String> = pictures.iter().map(|one| &one.id).collect();
        let body = json!({"envelope": envelope, "pictures": ids, "question": true,
            "session": self.me.session, "card": about.card.map(|card| card.id)});
        self.post(&page.id, &body)
    }

    /// What `session` is told of these messages of its page: each answer of its
    /// person that still holds. The option is in the agent's own words, so there
    /// is nothing left to read once it is told; what the person wrote themself it
    /// has to read.
    pub(super) fn chosen(
        &self,
        page: &Chat,
        messages: &[Message],
        session: &str,
    ) -> Result<Vec<Chosen>> {
        #[derive(Deserialize)]
        struct Found {
            questions: Vec<State>,
        }
        let theirs = |one: &&Message| one.verified && one.human && one.from.is_none();
        let mut answers = messages.iter().filter(theirs).peekable();
        if !page.page || answers.peek().is_none() {
            return Ok(Vec::new());
        }
        let path = self
            .me
            .asking(&self.host.names, &format!("chats/{}/questions", page.id));
        let found: Found = self.host.get(&path)?;
        let mut told = Vec::new();
        for message in answers {
            let holds = |one: &&State| one.answer_seq == Some(message.seq);
            let (Some(state), Some(answer)) =
                (found.questions.iter().find(holds), message.answer.as_ref())
            else {
                continue;
            };
            let question = self.message(page, state.seq)?.filter(|one| {
                one.verified && !one.human && one.id.as_deref() == Some(&*answer.question)
            });
            let Some(asked) = question.and_then(|one| one.question) else {
                continue;
            };
            let option = answer.option.and_then(|at| asked.options.get(at));
            let (number, before) = (state.seq.to_string(), (message.seq - 1).to_string());
            let mut words = vec![
                ("question", &*number),
                ("chat", &page.id),
                ("before", &before),
                ("session", session),
            ];
            let key = match option {
                Some(option) => {
                    words.push(("option", &option.label));
                    "choice_took"
                }
                None => "choice_words",
            };
            told.push(Chosen {
                text: passage(key, &words),
                read: option.map(|_| message.seq),
            });
        }
        Ok(told)
    }

    /// The same for one message that a listening session hears of.
    pub(super) fn chose(
        &self,
        page: &Chat,
        message: &Message,
        session: &str,
    ) -> Result<Option<Chosen>> {
        let told = self.chosen(page, std::slice::from_ref(message), session)?;
        Ok(told.into_iter().next())
    }
}
