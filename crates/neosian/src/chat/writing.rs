//! Writing to a chat: sealed for the people its signed title names, by keys
//! the person confirmed, and sent once even when an answer is lost.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::calling::{Aim, Heard};
use super::card::Card;
use super::envelope::{About, Envelope, Kind, TEXT_BYTES};
use super::host::{Fail, Result};
use super::keys::Bundle;
use super::pictures::Picture;
use super::question::{Answered, Asked};
use super::service::{Chat, Chats, StoredChat, title};
use super::words::{fill, say};
use crate::sealed_log::names::Told;

/// Which of the person's own agents a message is for.
#[derive(Default)]
pub struct Target {
    pub agent: Option<String>,
    pub project: Option<String>,
    pub session: Option<String>,
}

/// What the host answered to a message.
#[derive(Deserialize)]
pub struct Sent {
    pub seq: u64,
    /// When the person's own agents hear of it.
    #[serde(default)]
    pub heard: Vec<Heard>,
}

/// What is sent, and what the host has to know of it beside the envelope.
#[derive(Clone, Copy)]
pub enum Said<'a> {
    Title(&'a str),
    /// With the pictures it has, which the host stored already.
    Text(&'a str, &'a [Picture]),
    Question(&'a Asked),
    /// The number of the question, and the answer in words.
    Answer(u64, &'a Answered, &'a str),
    /// What is written on a board, and the same in short words.
    Entry(&'a Map<String, Value>, &'a str),
}

impl Target {
    pub fn is_empty(&self) -> bool {
        self.agent.is_none() && self.project.is_none() && self.session.is_none()
    }

    /// The same as the host may hear it. None where it says nothing.
    fn told(&self, names: &Told) -> Result<Option<Value>> {
        let named = self.project.as_deref().map(|name| {
            let said = names.say(name);
            said.ok_or_else(|| Fail::said("no_project_name"))
        });
        let project = named.transpose()?;
        let told = json!({"agent": self.agent, "project": project, "session": self.session});
        Ok((!self.is_empty()).then_some(told))
    }
}

impl Chats {
    /// Everyone a message is sealed for: this person, and the contact by the
    /// keys the person confirmed.
    pub(super) fn members(&self, contact: Option<&str>) -> Result<Vec<Bundle>> {
        let mut members = vec![self.own.current()];
        if let Some(id) = contact {
            let person = self
                .person(id)
                .ok_or_else(|| Fail::said("code_chat_contact_unavailable"))?;
            let bundle = person.current().map_err(|_| {
                let name = person.name.clone().unwrap_or_else(|| say("unnamed"));
                Fail::Said(fill("bad_contact_keys", &[("name", &name)]))
            })?;
            members.push(bundle);
        }
        Ok(members)
    }

    pub(super) fn envelope(
        &self,
        members: &[Bundle],
        place: (&str, Kind),
        text: &str,
        about: &About,
    ) -> Result<Envelope> {
        let id = uuid::Uuid::new_v4().to_string();
        self.envelope_as(id, members, place, text, about)
    }

    pub(super) fn envelope_as(
        &self,
        id: String,
        members: &[Bundle],
        place: (&str, Kind),
        text: &str,
        about: &About,
    ) -> Result<Envelope> {
        if text.len() > TEXT_BYTES {
            return Err(Fail::said("too_long"));
        }
        Envelope::write_as(id, &self.own, members, place, text, about)
            .map_err(|_| Fail::said("code_chat_keys_changed"))
    }

    /// Who writes, as a message or a title says it. A project's name is for
    /// the person's own agents alone.
    pub(super) fn about(&self, contact: Option<&str>, card: Option<Card>) -> About {
        let project = self.me.project.clone();
        About {
            agent: self.me.agent.clone(),
            card,
            project: project.filter(|_| contact.is_none()),
            ..About::default()
        }
    }

    /// Send a message, a question, an answer or a new title to a chat.
    pub fn send(&self, chat: &Chat, said: &Said, to: &Target, aim: &Aim) -> Result<Sent> {
        if chat.title.is_none() {
            return Err(Fail::said("bad_title"));
        }
        if !to.is_empty() && chat.contact.is_some() {
            return Err(Fail::said("own_only"));
        }
        let members = self.members(chat.contact.as_deref())?;
        let mut about = self.about(chat.contact.as_deref(), None);
        let (mut wake, mut body) = (None, json!({}));
        let (kind, text) = match said {
            Said::Title(title) => (Kind::Title, (*title).to_owned()),
            Said::Text(text, pictures) => {
                about.pictures = pictures.to_vec();
                if !pictures.is_empty() {
                    body["pictures"] = pictures.iter().map(|one| json!(one.id)).collect();
                }
                (Kind::Message, (*text).to_owned())
            }
            Said::Question(asked) => {
                about.question = Some((*asked).clone());
                body["question"] = json!(true);
                (Kind::Message, asked.written())
            }
            Said::Answer(seq, answered, text) => {
                about.answer = Some((*answered).clone());
                body["answers"] = json!(seq);
                (Kind::Message, (*text).to_owned())
            }
            Said::Entry(entry, text) => {
                about.entry = Some((*entry).clone());
                about.card = self.signs()?;
                (Kind::Entry, (*text).to_owned())
            }
        };
        if kind == Kind::Message {
            if let (true, Said::Answer(_, answered, _)) = (chat.page, said) {
                // On a session's page there is nobody else to call.
                about.reply_to = Some(answered.question.clone());
            } else {
                let called = self.call(chat, aim, to)?;
                (about.reply_to, about.tags) = (called.reply_to, called.tags);
                wake = called.wake;
            }
            about.card = self.signs()?;
        }
        let card = about.card.as_ref().map(|card| card.id.clone());
        body["envelope"] = json!(self.envelope(&members, (&chat.id, kind), &text, &about)?);
        body["to"] = json!(to.told(&self.host.names)?);
        body["wake"] = json!(wake);
        body["session"] = json!(self.me.session);
        body["card"] = json!(card.or_else(|| self.me.card.clone()));
        self.post(&chat.id, &body)
    }

    pub(super) fn post(&self, chat: &str, body: &Value) -> Result<Sent> {
        let path = format!("chats/{chat}/messages");
        // The host answers a repeated envelope with the stored message, so a
        // lost answer is asked for again and never becomes a second message.
        let sent: Result<Sent> = match self.host.post(&path, body) {
            Err(Fail::Unreachable) => self.host.post(&path, body),
            done => done,
        };
        match sent {
            Err(Fail::Unreachable) => Err(Fail::said("unconfirmed")),
            done => done,
        }
    }

    /// Open a chat with its first message; with nobody but the person's own
    /// agents when there is no contact.
    pub fn start(
        &self,
        contact: Option<&str>,
        (named, text): (&str, &str),
        to: &Target,
        aim: &Aim,
    ) -> Result<Chat> {
        let contact = contact.map(|wanted| self.find(wanted)).transpose()?;
        if !to.is_empty() && contact.is_some() {
            return Err(Fail::said("own_only"));
        }
        let other = contact.map(|person| person.id.as_str());
        let members = self.members(other)?;
        let id = uuid::Uuid::new_v4().to_string();
        let title = title(named);
        let called = self.begin(aim, to, contact.is_some())?;
        let plain = self.about(other, None);
        let card = self.signs()?;
        let about = About {
            tags: called.tags,
            ..self.about(other, card)
        };
        let to = to.told(&self.host.names)?;
        let body = json!({
            "id": id,
            "contact_id": other,
            "title": self.envelope(&members, (&id, Kind::Title), &title, &plain)?,
            "message": self.envelope(&members, (&id, Kind::Message), text, &about)?,
            "to": to,
            "wake": called.wake,
            "session": self.me.session,
            "card": about.card.map(|card| card.id),
        });
        match self.host.post::<StoredChat>("chats", &body) {
            Ok(stored) => Ok(self.shown(stored)),
            // The ID is this chat's alone: finding it means the chat exists.
            Err(Fail::Unreachable) => self.chat(&id).map_err(|_| Fail::said("unconfirmed")),
            Err(fail) => Err(fail),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Target, Told};
    use crate::sealed_log::names::Names;

    #[test]
    fn a_receiver_names_its_project_as_the_host_may_hear_it() {
        let to = |project: Option<&str>| Target {
            agent: Some("vibe".into()),
            project: project.map(str::to_owned),
            session: None,
        };
        let names = Names::new([7; 32]);
        let sealed = Told::Sealed(names.clone());
        let said = |to: &Target, told: &Told| to.told(told).ok().flatten();
        let project = |told: &Told| said(&to(Some("shop")), told).map(|to| to["project"].clone());
        assert_eq!(project(&Told::AsItIs), Some(json!("shop")));
        assert_eq!(project(&sealed), Some(json!(names.seal("shop"))));
        // Nothing is sent before the name can be sealed.
        assert!(to(Some("shop")).told(&Told::NotAtAll).is_err());
        let plain = json!({"agent": "vibe", "project": null, "session": null});
        assert_eq!(said(&to(None), &Told::NotAtAll), Some(plain));
        assert_eq!(said(&Target::default(), &sealed), None);
    }
}
