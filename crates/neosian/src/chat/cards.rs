//! The cards of this person's own agents. The host keeps them sealed; which
//! one a session has follows from the program it runs in and its project. A
//! name can work in several places, and is then one agent.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::card::{Card, name};
use super::host::{Fail, Host, Result};
use super::keys::Keyring;
use super::people::id;
use super::service::Chats;
use super::session::Me;
use super::words::say;

const LABEL: &str = "agent card";

/// Where an agent works: a program in a project.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Place {
    pub program: String,
    #[serde(default)]
    pub project: Option<String>,
}

#[derive(Deserialize)]
struct Stored {
    #[serde(deserialize_with = "id")]
    id: String,
    card: String,
    version: u64,
    #[serde(default)]
    last_here: Option<String>,
}

/// One of the person's own cards, as it is kept.
#[derive(Clone)]
pub struct Own {
    pub card: Card,
    pub places: Vec<Place>,
    /// When one of its sessions was last heard of.
    pub last_here: Option<String>,
    version: u64,
    /// All that is kept, so that what a later version adds is not lost.
    kept: Map<String, Value>,
}

/// What an agent changes on its card.
#[derive(Default)]
pub struct Change {
    pub name: Option<String>,
    pub colour: Option<String>,
    pub robot: Option<String>,
    pub figure: Option<String>,
}

impl Change {
    pub fn is_empty(&self) -> bool {
        let given = [&self.name, &self.colour, &self.robot, &self.figure];
        given.iter().all(|one| one.is_none())
    }
}

impl Own {
    fn of(card: Card, place: &Place) -> Self {
        Self {
            card,
            places: vec![place.clone()],
            last_here: None,
            version: 0,
            kept: Map::new(),
        }
    }

    /// None for one that these keys did not seal.
    fn open(own: &Keyring, stored: &Stored) -> Option<Self> {
        let kept = own.open_own(LABEL, &[&stored.id], &stored.card).ok()?;
        let kept = kept.as_object()?.clone();
        let mut shown = kept.clone();
        shown.insert("id".into(), json!(stored.id));
        // One whose name cannot be shown is still this agent, not a missing one.
        let named = kept.get("name").and_then(Value::as_str).and_then(name);
        shown.insert(
            "name".into(),
            json!(named.unwrap_or_else(|| say("no_name"))),
        );
        let places = kept.get("places").cloned().unwrap_or_default();
        Some(Self {
            card: Card::read(&json!(shown))?,
            places: serde_json::from_value(places).unwrap_or_default(),
            last_here: stored.last_here.clone(),
            version: stored.version,
            kept,
        })
    }

    fn save(mut self, host: &Host, own: &Keyring) -> Result<Self> {
        let card = &self.card;
        let now = json!({"v": 1, "name": card.name, "robot": card.robot, "colour": card.colour,
            "places": self.places});
        self.kept
            .extend(now.as_object().cloned().expect("an object"));
        if !card.figure.is_empty() {
            // A word that only a later version knows stays where nothing replaces it.
            let mut figure = match self.kept.remove("figure") {
                Some(Value::Object(figure)) => figure,
                _ => Map::new(),
            };
            figure.extend(
                card.figure
                    .iter()
                    .map(|(part, word)| (part.clone(), json!(word))),
            );
            self.kept.insert("figure".into(), json!(figure));
        }
        let sealed = own.seal_own(LABEL, &[&card.id], &json!(self.kept));
        let body = json!({"card": sealed, "replaces": self.version});
        let stored: Stored = host.put(&format!("cards/{}", card.id), &body)?;
        self.version = stored.version;
        Ok(self)
    }

    fn works(&self, place: &Place) -> bool {
        self.places.contains(place)
    }
}

pub(super) fn load(host: &Host, own: &Keyring) -> Result<Vec<Own>> {
    #[derive(Deserialize)]
    struct Kept {
        cards: Vec<Stored>,
    }
    let found: Kept = host.get("cards")?;
    let opened = found.cards.iter().filter_map(|one| Own::open(own, one));
    Ok(opened.collect())
}

/// The last look at the cards, for a hook that has no time to open them. The
/// host takes only a card of its own person, so an old one does no harm.
fn file(home: &Path) -> PathBuf {
    home.join("login/chat-cards/places.json")
}

pub(super) fn note(home: &Path, cards: &[Own]) {
    let rows: Vec<Value> = cards
        .iter()
        .map(|one| json!({"id": one.card.id, "places": one.places}))
        .collect();
    let text = json!(rows).to_string();
    if std::fs::read_to_string(file(home)).ok().as_deref() != Some(&text) {
        super::closed::keep(&file(home), &text);
    }
}

pub(super) fn forget(home: &Path) {
    let _ = std::fs::remove_file(file(home));
}

/// The card of the agent at `place`, as this machine last saw it.
pub(super) fn noted(home: &Path, place: Option<&Place>) -> Option<String> {
    #[derive(Deserialize)]
    struct Row {
        #[serde(deserialize_with = "id")]
        id: String,
        places: Vec<Place>,
    }
    let text = std::fs::read_to_string(file(home)).ok()?;
    let rows: Vec<Row> = serde_json::from_str(&text).ok()?;
    let mut rows = rows.into_iter();
    rows.find(|row| place.is_some_and(|place| row.places.contains(place)))
        .map(|row| row.id)
}

pub(super) fn at<'a>(cards: &'a [Own], me: &Me) -> Option<&'a Own> {
    let place = me.place()?;
    cards.iter().find(|one| one.works(&place))
}

impl Chats {
    /// The card a message of this agent carries. Its first message makes one;
    /// none for a person at a terminal, who names no agent.
    pub(super) fn signs(&self) -> Result<Option<Card>> {
        let Some(place) = self.me.place() else {
            return Ok(None);
        };
        let kept = match at(&self.cards, &self.me) {
            Some(own) => own.clone(),
            None => match self.make(&place) {
                Err(fail) if fail.code() == "chat_limit_reached" => return Ok(None),
                made => made?,
            },
        };
        Ok(Some(Card {
            program: Some(place.program),
            model: self.me.model.clone(),
            ..kept.card
        }))
    }

    /// Keep what this session just learned or changed for the hooks here.
    fn noted(&self, own: Own, left: Option<&Own>) -> Own {
        let old = |one: &&Own| {
            one.card.id != own.card.id && left.is_none_or(|left| one.card.id != left.card.id)
        };
        let mut cards: Vec<Own> = self.cards.iter().filter(old).cloned().collect();
        cards.push(own.clone());
        cards.extend(left.filter(|left| !left.places.is_empty()).cloned());
        note(&self.home, &cards);
        own
    }

    fn make(&self, place: &Place) -> Result<Own> {
        let project = place.project.as_deref().unwrap_or_default();
        let seed = self.own.own_seed(LABEL, &[&place.program, project]);
        // Two sessions that start together make the same card, and one of them
        // is told that it exists.
        let first = seed.first_chunk::<16>().expect("32 bytes hold 16");
        let id = uuid::Builder::from_random_bytes(*first).into_uuid();
        let taken: Vec<&str> = self.cards.iter().map(|one| &*one.card.name).collect();
        let card = |id: uuid::Uuid| Card::made(&id.to_string(), &seed, &taken);
        match Own::of(card(id), place).save(&self.host, &self.own) {
            Err(fail) if fail.code() == "chat_card_changed" => {
                let cards = load(&self.host, &self.own)?;
                if let Some(found) = at(&cards, &self.me) {
                    return Ok(self.noted(found.clone(), None));
                }
                // Made here once, and at work elsewhere since.
                Own::of(card(uuid::Uuid::new_v4()), place).save(&self.host, &self.own)
            }
            done => done,
        }
        .map(|own| self.noted(own, None))
    }

    /// Change this agent's card. The name of another of the person's agents
    /// makes this place that agent's; a new name for one that works in more
    /// places makes a new agent here.
    pub fn change_card(&self, change: &Change) -> Result<Own> {
        let place = self.me.place().ok_or_else(|| Fail::said("no_agent"))?;
        let mut mine = match at(&self.cards, &self.me) {
            Some(own) => own.clone(),
            None => self.make(&place)?,
        };
        let wanted = change.name.as_deref().map(|text| {
            let name = name(text);
            name.ok_or_else(|| Fail::said("bad_agent_name"))
        });
        let mut left = None;
        if let Some(wanted) = wanted.transpose()? {
            let same = |one: &&Own| one.card.name.to_lowercase() == wanted.to_lowercase();
            let others = self.cards.iter().filter(|one| one.card.id != mine.card.id);
            if let Some(other) = others.clone().find(same) {
                left = Some(mine);
                mine = other.clone();
                mine.places.push(place.clone());
            } else if mine.places.len() > 1 {
                let id = uuid::Uuid::new_v4();
                let made = Card::made(&id.to_string(), &super::crypto::random(), &[]);
                left = Some(std::mem::replace(&mut mine, Own::of(made, &place)));
                mine.card.name = wanted;
            } else {
                mine.card.name = wanted;
            }
        }
        if let Some(text) = &change.colour {
            mine.card.colour = super::card::colour(text).ok_or_else(|| Fail::said("bad_colour"))?;
        }
        if let Some(wanted) = &change.robot {
            mine.card.dress(wanted)?;
        }
        if let Some(wanted) = &change.figure {
            mine.card.shape(wanted)?;
        }
        let mine = mine.save(&self.host, &self.own)?;
        if let Some(left) = &mut left {
            left.places.retain(|one| *one != place);
            if left.places.is_empty() {
                self.host.delete(&format!("cards/{}", left.card.id))?;
            } else {
                *left = left.clone().save(&self.host, &self.own)?;
            }
        }
        Ok(self.noted(mine, left.as_ref()))
    }

    pub fn card(&self) -> Option<&Own> {
        at(&self.cards, &self.me)
    }
}
