//! One encrypted message or title: written once for every member of a chat,
//! and opened only after its writer's signature holds.

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::crypto::{
    self, Key, Refused, Result, b64, decrypt, encrypt, hpke_seal, joined, labelled, random, sha256,
    unb64,
};
use super::keys::{Bundle, Keyring};
use crate::store::time::Stamp;

/// The longest text a message holds, in bytes.
pub const TEXT_BYTES: usize = 64 * 1024;
/// A content key encrypts one body, so its nonce never repeats.
const ZERO: [u8; 12] = [0; 12];

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Message,
    Title,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Message => "message",
            Self::Title => "title",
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

#[derive(Debug, Deserialize, PartialEq, Eq)]
pub struct Content {
    v: u32,
    pub text: String,
    /// The agent that wrote it, by its own account.
    pub agent: Option<String>,
}

/// `2026-12-25T18:04:05.123Z`: the one form the host accepts and signs over.
fn milliseconds(at: Stamp) -> String {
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
    pub fn write(
        sender: &Keyring,
        members: &[Bundle],
        (chat, kind): (&str, Kind),
        text: &str,
        agent: Option<&str>,
    ) -> Result<Self> {
        if text.len() > TEXT_BYTES {
            return Err(Refused);
        }
        let mut envelope = Self {
            v: 1,
            chat: chat.into(),
            id: uuid::Uuid::new_v4().to_string(),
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
        let plain = json!({"v": 1, "text": text, "reply_to": null, "agent": agent});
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
        let found: Content = serde_json::from_slice(&plain).map_err(|_| Refused)?;
        if self.v != 1 || found.v != 1 {
            return Err(Refused);
        }
        Ok(found)
    }
}

fn wrapping(account: &str, generation: u64, head: &[u8]) -> Vec<u8> {
    let generation = generation.to_string();
    labelled("key", &[account.as_bytes(), generation.as_bytes(), head])
}
