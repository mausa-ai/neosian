//! Writing to a chat: sealed for the people its signed title names, by keys
//! the person confirmed, and sent once even when an answer is lost.

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::envelope::{Envelope, Kind, TEXT_BYTES};
use super::host::{Fail, Result};
use super::keys::Bundle;
use super::service::{Chat, Chats, StoredChat, title};
use super::words::{fill, say};

/// Which of the person's own agents a message is for.
#[derive(Default, Serialize)]
pub struct Target {
    pub agent: Option<String>,
    pub project: Option<String>,
    pub session: Option<String>,
}

impl Target {
    fn is_empty(&self) -> bool {
        self.agent.is_none() && self.project.is_none() && self.session.is_none()
    }
}

/// Who writes: the agent's name, and the session answers should come back to.
pub struct Writer<'a> {
    pub agent: Option<&'a str>,
    pub session: Option<&'a str>,
}

impl Chats {
    /// Everyone a message is sealed for: this person, and the contact by the
    /// keys the person confirmed.
    fn members(&self, contact: Option<&str>) -> Result<Vec<Bundle>> {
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

    fn envelope(
        &self,
        members: &[Bundle],
        place: (&str, Kind),
        text: &str,
        agent: Option<&str>,
    ) -> Result<Envelope> {
        if text.len() > TEXT_BYTES {
            return Err(Fail::said("too_long"));
        }
        Envelope::write(&self.own, members, place, text, agent)
            .map_err(|_| Fail::said("code_chat_keys_changed"))
    }

    /// Send a message, or a new title, to a chat; answers its number.
    pub fn send(
        &self,
        chat: &Chat,
        (kind, text): (Kind, &str),
        to: &Target,
        writer: &Writer,
    ) -> Result<u64> {
        if chat.title.is_none() {
            return Err(Fail::said("bad_title"));
        }
        if !to.is_empty() && chat.contact.is_some() {
            return Err(Fail::said("own_only"));
        }
        #[derive(Deserialize)]
        struct Sent {
            seq: u64,
        }
        let members = self.members(chat.contact.as_deref())?;
        let envelope = self.envelope(&members, (&chat.id, kind), text, writer.agent)?;
        let to = (!to.is_empty()).then_some(to);
        let body = json!({"envelope": envelope, "to": to, "session": writer.session});
        let path = format!("chats/{}/messages", chat.id);
        // The host answers a repeated envelope with the stored message, so a
        // lost answer is asked for again and never becomes a second message.
        let sent: Result<Sent> = match self.host.post(&path, &body) {
            Err(Fail::Unreachable) => self.host.post(&path, &body),
            done => done,
        };
        match sent {
            Ok(sent) => Ok(sent.seq),
            Err(Fail::Unreachable) => Err(Fail::said("unconfirmed")),
            Err(fail) => Err(fail),
        }
    }

    /// Open a chat with its first message; with nobody but the person's own
    /// agents when there is no contact.
    pub fn start(
        &self,
        contact: Option<&str>,
        (named, text): (&str, &str),
        to: &Target,
        writer: &Writer,
    ) -> Result<Chat> {
        let contact = contact.map(|wanted| self.find(wanted)).transpose()?;
        if !to.is_empty() && contact.is_some() {
            return Err(Fail::said("own_only"));
        }
        let members = self.members(contact.map(|person| person.id.as_str()))?;
        let id = uuid::Uuid::new_v4().to_string();
        let title = title(named);
        let to = (!to.is_empty()).then_some(to);
        let body = json!({
            "id": id,
            "contact_id": contact.map(|person| &person.id),
            "title": self.envelope(&members, (&id, Kind::Title), &title, writer.agent)?,
            "message": self.envelope(&members, (&id, Kind::Message), text, writer.agent)?,
            "to": to,
            "session": writer.session,
        });
        match self.host.post::<StoredChat>("chats", &body) {
            Ok(stored) => Ok(self.shown(stored)),
            // The ID is this chat's alone: finding it means the chat exists.
            Err(Fail::Unreachable) => self.chat(&id).map_err(|_| Fail::said("unconfirmed")),
            Err(fail) => Err(fail),
        }
    }
}
