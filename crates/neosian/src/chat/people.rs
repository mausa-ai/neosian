//! The people this person is connected to. Their keys come from the card the
//! person's own browser sealed when both agreed; the host's list may only
//! continue it.

use serde::de::Error;
use serde::{Deserialize, Deserializer};

use super::crypto::{Refused, Result};
use super::keys::{Bundle, Keyring, follow};
use crate::login::terminal::clean;

const NAME_CHARS: usize = 40;

/// An ID from the host, refused unless it is a UUID in its one form: it is
/// shown to agents and becomes part of paths.
pub fn id<'de, D: Deserializer<'de>>(from: D) -> std::result::Result<String, D::Error> {
    let text = String::deserialize(from)?;
    match uuid::Uuid::try_parse(&text) {
        Ok(id) if id.to_string() == text => Ok(text),
        _ => Err(D::Error::custom("not an ID")),
    }
}

/// A contact as the host lists it.
#[derive(Clone, Deserialize)]
pub struct Listed {
    #[serde(deserialize_with = "id")]
    pub id: String,
    card: String,
    pub state: String,
    pub receiving: bool,
    bundles: Vec<Bundle>,
}

#[derive(Deserialize)]
struct Card {
    v: u32,
    account: String,
    name: String,
    bundles: Vec<Bundle>,
}

pub struct Person {
    pub id: String,
    /// What they called themself, as [`label`] shows it; none when the card
    /// cannot be opened.
    pub name: Option<String>,
    pub state: String,
    pub receiving: bool,
    /// Keys the person confirmed, oldest first.
    trusted: Vec<Bundle>,
    published: Vec<Bundle>,
}

/// A line without what a terminal would obey or a reader could not see.
pub fn plain(line: &str) -> String {
    clean(line, usize::MAX, false)
}

/// One line of printable text: a name is shown to a person and to agents.
pub fn one_line(text: &str, most: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    plain(&words.join(" ")).chars().take(most).collect()
}

/// Someone's name where it stands inside neosian's own sentences: short, and
/// without the punctuation a sentence of their own would need.
pub fn label(text: &str) -> String {
    let kept: String = text
        .chars()
        .filter(|ch| ch.is_alphanumeric() || ch.is_whitespace() || "'-._".contains(*ch))
        .collect();
    one_line(&kept, NAME_CHARS).trim().to_owned()
}

impl Person {
    pub fn read(own: &Keyring, listed: Listed) -> Self {
        let mut person = Self {
            id: listed.id,
            name: None,
            state: listed.state,
            receiving: listed.receiving,
            trusted: Vec::new(),
            published: listed.bundles,
        };
        let card = own
            .open_own("card", &[&person.id], &listed.card)
            .ok()
            .and_then(|card| serde_json::from_value::<Card>(card).ok())
            .filter(|card| card.v == 1 && card.account == person.id && !card.bundles.is_empty());
        if let Some(card) = card {
            person.name = Some(label(&card.name)).filter(|name| !name.is_empty());
            person.trusted = card.bundles;
        }
        person
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({"id": self.id, "name": self.name, "state": self.state,
            "receiving": self.receiving, "verified": self.current().is_ok()})
    }

    /// Their newest keys: what a message to them is sealed for.
    pub fn current(&self) -> Result<Bundle> {
        follow(self.trusted.last().ok_or(Refused)?, &self.published).cloned()
    }

    /// The key that signed their messages of one generation.
    pub fn signing(&self, generation: u64) -> Result<String> {
        let known = self
            .trusted
            .iter()
            .rfind(|bundle| bundle.generation <= generation)
            .ok_or(Refused)?;
        let between: Vec<Bundle> = self
            .published
            .iter()
            .filter(|bundle| bundle.generation <= generation)
            .cloned()
            .collect();
        let found = follow(known, &between)?;
        if found.generation != generation {
            return Err(Refused);
        }
        Ok(found.sign.clone())
    }
}
