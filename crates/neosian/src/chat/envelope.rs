//! One encrypted message or title: written once for every member of a chat,
//! and opened only after its writer's signature holds.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::card::{Card, name};
use super::crypto::{
    self, Key, Refused, Result, b64, decrypt, encrypt, hpke_seal, joined, labelled, random, sha256,
    unb64,
};
use super::keys::{Bundle, Keyring};
use super::looked::Looked;
use super::pictures::Picture;
use super::question::{Answered, Asked};
use super::videos::Video;
use crate::store::time::Stamp;

/// The longest text a message holds, in bytes.
pub const TEXT_BYTES: usize = 64 * 1024;
/// The most agents one message names.
pub const TAGS: usize = 16;
/// A content key encrypts one body, so its nonce never repeats.
const ZERO: [u8; 12] = [0; 12];

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Message,
    Title,
    /// Something written on a board.
    Entry,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Message => "message",
            Self::Title => "title",
            Self::Entry => "entry",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Wrapped {
    account: String,
    generation: u64,
    key: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Envelope {
    v: u32,
    pub chat: String,
    pub id: String,
    pub kind: Kind,
    pub from: String,
    pub generation: u64,
    pub sent_at: String,
    keys: Vec<Wrapped>,
    body: String,
    #[serde(default)]
    signature: String,
}

/// Someone a message is for. An agent of an older version has no ID.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Tag {
    pub id: Option<String>,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tags {
    Named(Vec<Tag>),
    All,
}

impl Default for Tags {
    fn default() -> Self {
        Self::Named(Vec::new())
    }
}

impl Serialize for Tags {
    fn serialize<S: serde::Serializer>(&self, to: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Self::Named(tags) => tags.serialize(to),
            Self::All => to.serialize_str("all"),
        }
    }
}

impl Tags {
    fn read(value: &Value) -> Self {
        if value == "all" {
            return Self::All;
        }
        let tags = value.as_array().into_iter().flatten().take(TAGS);
        let one = |tag: &Value| {
            Some(Tag {
                id: tag.get("id").and_then(Value::as_str).map(str::to_owned),
                name: name(tag.get("name")?.as_str()?)?,
            })
        };
        Self::Named(tags.filter_map(one).collect())
    }
}

/// What a message holds beside its text, as its writer says it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    /// The program of the agent that wrote it.
    pub agent: Option<String>,
    pub card: Option<Card>,
    /// Only between one's own agents.
    pub project: Option<String>,
    /// The ID of the message it answers.
    pub reply_to: Option<String>,
    pub tags: Tags,
    pub question: Option<Asked>,
    pub answer: Option<Answered>,
    /// What it does on a board (`board.rs`).
    pub entry: Option<Map<String, Value>>,
    pub pictures: Vec<Picture>,
    /// Only written: nobody but the web app reads a session's page.
    pub video: Option<Video>,
    /// The agent looked at them in its work, and nobody chose them.
    pub looked: Option<Looked>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Content {
    pub text: String,
    pub about: About,
    /// Says that a person wrote it. Only with the host's word is it so.
    pub human: bool,
}

impl Content {
    /// A field that is not what it should be is as good as absent; without a
    /// text, or in another version, it is nothing that can be shown.
    fn read(plain: &[u8]) -> Option<Self> {
        let found: Value = serde_json::from_slice(plain).ok()?;
        let text = |key: &str| found.get(key).and_then(Value::as_str).map(str::to_owned);
        if found.get("v").and_then(Value::as_f64) != Some(1.0) {
            return None;
        }
        Some(Self {
            text: text("text")?,
            human: found.get("human") == Some(&Value::Bool(true)),
            about: About {
                agent: text("agent"),
                card: found.get("card").and_then(Card::read),
                project: text("project"),
                reply_to: text("reply_to"),
                tags: found.get("tags").map(Tags::read).unwrap_or_default(),
                question: found.get("question").and_then(Asked::read),
                answer: found.get("answer").and_then(Answered::read),
                entry: found.get("entry").and_then(Value::as_object).cloned(),
                pictures: found.get("pictures").map(Picture::list).unwrap_or_default(),
                video: None,
                looked: found.get("looked").and_then(Looked::read),
            },
        })
    }
}

/// A count as every reader takes it: JSON has one kind of number, and beyond 53
/// bits a browser rounds it.
pub(super) fn whole(value: &Value) -> u64 {
    let whole = value.as_f64().filter(|number| number.fract() == 0.0);
    let whole = whole.filter(|number| (1.0..9_007_199_254_740_992.0).contains(number));
    whole.map_or(0, |number| number as u64)
}

/// `2026-12-25T18:04:05.123Z`: the one form the host accepts and signs over.
pub(super) fn milliseconds(at: Stamp) -> String {
    let micros = at.instant().rem_euclid(1_000_000);
    format!("{}.{:03}Z", &at.utc().iso()[..19], micros / 1000)
}

impl Envelope {
    fn header(&self) -> Vec<u8> {
        labelled(
            "header",
            &[
                self.chat.as_bytes(),
                self.id.as_bytes(),
                self.kind.name().as_bytes(),
                self.from.as_bytes(),
                self.generation.to_string().as_bytes(),
                self.sent_at.as_bytes(),
            ],
        )
    }

    /// The accounts it was sealed for, in order. Its signature covers them.
    pub fn members(&self) -> Vec<String> {
        let mut accounts: Vec<String> = self.keys.iter().map(|key| key.account.clone()).collect();
        accounts.sort();
        accounts
    }

    fn signed(&self) -> Result<Vec<u8>> {
        let numbers: Vec<String> = self
            .keys
            .iter()
            .map(|key| key.generation.to_string())
            .collect();
        let mut parts: Vec<&[u8]> = Vec::new();
        for (key, number) in self.keys.iter().zip(&numbers) {
            parts.extend([
                key.account.as_bytes(),
                number.as_bytes(),
                key.key.as_bytes(),
            ]);
        }
        Ok(labelled(
            "message",
            &[
                &self.header(),
                &sha256(&joined(&parts)),
                &sha256(&unb64(&self.body)?),
            ],
        ))
    }

    /// `text` for every one of `members`, the sender among them.
    #[cfg(test)]
    pub fn write(
        sender: &Keyring,
        members: &[Bundle],
        place: (&str, Kind),
        text: &str,
        about: &About,
    ) -> Result<Self> {
        let id = uuid::Uuid::new_v4().to_string();
        Self::write_as(id, sender, members, place, text, about)
    }

    /// The same under an ID that is known already.
    pub fn write_as(
        id: String,
        sender: &Keyring,
        members: &[Bundle],
        (chat, kind): (&str, Kind),
        text: &str,
        about: &About,
    ) -> Result<Self> {
        if text.len() > TEXT_BYTES {
            return Err(Refused);
        }
        let mut envelope = Self {
            v: 1,
            chat: chat.into(),
            id,
            kind,
            from: sender.account.clone(),
            generation: sender.generation(),
            sent_at: milliseconds(Stamp::now()),
            keys: Vec::new(),
            body: String::new(),
            signature: String::new(),
        };
        let head = envelope.header();
        let content: Key = random();
        for member in members {
            envelope.keys.push(Wrapped {
                account: member.account.clone(),
                generation: member.generation,
                key: hpke_seal(
                    &member.encrypt,
                    &wrapping(&member.account, member.generation, &head),
                    &content,
                )?,
            });
        }
        let mut plain = json!({"v": 1, "text": text, "reply_to": about.reply_to,
            "agent": about.agent, "card": about.card, "project": about.project,
            "tags": about.tags, "question": about.question, "answer": about.answer});
        if let Some(entry) = &about.entry {
            plain["entry"] = json!(entry);
        }
        if !about.pictures.is_empty() {
            let pictures = about.pictures.iter().map(Picture::written);
            plain["pictures"] = pictures.collect();
        }
        if let Some(video) = &about.video {
            plain["video"] = video.written();
        }
        if let Some(looked) = &about.looked {
            plain["looked"] = json!(looked);
        }
        let plain = serde_json::to_vec(&plain).map_err(|_| Refused)?;
        envelope.body = b64(&encrypt(&content, ZERO, &head, &plain));
        envelope.signature = sender.sign(envelope.generation, &envelope.signed()?)?;
        Ok(envelope)
    }

    /// Open it as one of its members. `sign` is the writer's key of the
    /// envelope's generation, from a contact card or one's own keyring,
    /// never from the envelope or the host.
    pub fn read(&self, reader: &Keyring, sign: &str) -> Result<Content> {
        crypto::verify(sign, &self.signature, &self.signed()?)?;
        let mine = self
            .keys
            .iter()
            .find(|key| key.account == reader.account)
            .ok_or(Refused)?;
        let head = self.header();
        let info = wrapping(&mine.account, mine.generation, &head);
        let content: Key = reader
            .unwrap(mine.generation, &info, &mine.key)?
            .try_into()
            .map_err(|_| Refused)?;
        let plain = decrypt(&content, &ZERO, &head, &unb64(&self.body)?)?;
        let known = self.v == 1;
        Content::read(&plain).filter(|_| known).ok_or(Refused)
    }
}

fn wrapping(account: &str, generation: u64, head: &[u8]) -> Vec<u8> {
    let generation = generation.to_string();
    labelled("key", &[account.as_bytes(), generation.as_bytes(), head])
}
