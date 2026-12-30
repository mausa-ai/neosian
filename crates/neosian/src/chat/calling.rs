//! Whom a message calls. An answer calls the agent that wrote the message, a
//! name the one that has it, `all` everyone who took part. Who needs no answer
//! calls nobody, and the message is read at the next turn.

use serde::Deserialize;
use serde_json::{Value, json};

use super::card::name;
use super::envelope::{TAGS, Tag, Tags};
use super::host::{Fail, Result};
use super::people::id;
use super::reading::Window;
use super::service::{Chat, Chats, Message};
use super::words::{fill, say};
use super::writing::Target;

/// How much of a chat is looked through for who took part.
const LOOKED: usize = 100;

/// Whom a message is for, as its writer gives it.
#[derive(Default)]
pub struct Aim {
    /// Names, separated by commas, or `all`.
    pub to: Option<String>,
    /// The number of the message it answers.
    pub reply_to: Option<u64>,
    /// Whether whoever it is for has to read it now.
    pub answer_needed: bool,
}

impl Aim {
    /// Refuse what names several agents, for a question.
    pub(super) fn one(&self) -> Result<()> {
        match wanted(self.to.as_deref().unwrap_or_default())? {
            Tags::Named(tags) if tags.len() < 2 => Ok(()),
            _ => Err(Fail::said("one_asked")),
        }
    }
}

/// The same, as the message and the host take it.
#[derive(Default)]
pub(super) struct Called {
    pub reply_to: Option<String>,
    pub tags: Tags,
    /// Without it the message goes to whoever handles the chat.
    pub wake: Option<Value>,
}

/// When one of the person's own agents hears of a message.
#[derive(Deserialize, serde::Serialize)]
pub struct Heard {
    #[serde(default, deserialize_with = "card")]
    pub card_id: Option<String>,
    pub session: Option<String>,
    pub when: String,
    #[serde(default)]
    pub other_session: bool,
}

fn card<'de, D: serde::Deserializer<'de>>(
    from: D,
) -> std::result::Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    struct Id(#[serde(deserialize_with = "id")] String);
    Ok(Option::<Id>::deserialize(from)?.map(|one| one.0))
}

/// An agent that wrote in a chat, by its last message.
struct Here<'a> {
    seq: u64,
    id: Option<&'a str>,
    name: String,
    whose: Option<&'a str>,
}

/// Every agent once, the last to write first.
fn agents(messages: &[Message]) -> Vec<Here<'_>> {
    let mut found: Vec<Here> = Vec::new();
    for one in messages.iter().rev() {
        if !one.verified || one.title || one.human {
            continue;
        }
        let whose = one.from.as_deref();
        let here = match (&one.card, &one.agent) {
            (Some(card), _) => Here {
                seq: one.seq,
                id: Some(&card.id),
                name: card.name.clone(),
                whose,
            },
            (None, Some(agent)) => Here {
                seq: one.seq,
                id: None,
                name: agent.clone(),
                whose,
            },
            _ => continue,
        };
        let same = |known: &Here| {
            known.whose == here.whose
                && known.id == here.id
                && (here.id.is_some() || known.name == here.name)
        };
        if !found.iter().any(same) {
            found.push(here);
        }
    }
    found
}

fn is(one: &str, wanted: &str) -> bool {
    one.to_lowercase() == wanted.to_lowercase()
}

/// The names as someone writes them, `@` and all.
fn wanted(to: &str) -> Result<Tags> {
    let given = to
        .split(',')
        .map(|text| text.trim().trim_start_matches('@'));
    let given: Vec<&str> = given.filter(|text| !text.is_empty()).collect();
    if given.iter().any(|text| is(text, "all")) {
        return Ok(Tags::All);
    }
    if given.len() > TAGS {
        return Err(Fail::said("many_names"));
    }
    let named = given.iter().filter_map(|text| {
        let name = name(text)?;
        Some(Tag { id: None, name })
    });
    Ok(Tags::Named(named.collect()))
}

impl Chats {
    /// Whom a new chat's first message calls: only the person's own agents
    /// can be named before anyone has written.
    pub(super) fn begin(&self, aim: &Aim, target: &Target, contact: bool) -> Result<Called> {
        self.resolve(aim, target, &[], contact.then_some(""))
    }

    pub(super) fn call(&self, chat: &Chat, aim: &Aim, target: &Target) -> Result<Called> {
        let nobody = aim.to.is_none() && aim.reply_to.is_none() && target.is_empty();
        let guessed = nobody && aim.answer_needed;
        let messages = match aim.to.is_some() || guessed {
            true => {
                let window = Window {
                    after: None,
                    before: None,
                    limit: LOOKED,
                };
                self.page(chat, &window)?.0
            }
            false => Vec::new(),
        };
        let person = chat.contact.as_ref();
        let person = person.map(|_| chat.name.as_deref().unwrap_or_default());
        let mut called = self.resolve(aim, target, &messages, person)?;
        if guessed {
            called.wake = self.meant(&messages)?;
        }
        if let Some(seq) = aim.reply_to {
            let found = self.message(chat, seq)?;
            let id = found.filter(|one| one.verified).and_then(|one| one.id);
            let missing = || Fail::Said(fill("bad_reply", &[("seq", &seq.to_string())]));
            called.reply_to = Some(id.ok_or_else(missing)?);
            if aim.answer_needed && target.is_empty() {
                let wake = called.wake.get_or_insert_with(|| json!({}));
                let writers = &mut wake["writers_of"];
                let mut seqs = writers.as_array().cloned().unwrap_or_default();
                if !seqs.contains(&json!(seq)) {
                    seqs.push(json!(seq));
                }
                *writers = json!(seqs);
            }
        }
        Ok(called)
    }

    /// Whom a message is for that names nobody: the one other agent in the chat.
    /// Of several its writer has to say which. Without one the host picks.
    fn meant(&self, messages: &[Message]) -> Result<Option<Value>> {
        let me = |one: &Here| one.whose.is_none() && one.id == self.me.card.as_deref();
        let others = agents(messages).into_iter().filter(|one| !me(one));
        match others.collect::<Vec<_>>().as_slice() {
            [] => Ok(None),
            [one] => Ok(Some(json!({"writers_of": [one.seq]}))),
            several => {
                let shown = |one: &Here| super::show::called(&one.name, one.whose.is_some());
                let names: Vec<String> = several.iter().map(shown).collect();
                Err(Fail::Said(fill(
                    "say_whom",
                    &[("names", &names.join(", "))],
                )))
            }
        }
    }

    /// `person`: the contact's name, in a chat with one.
    fn resolve(
        &self,
        aim: &Aim,
        target: &Target,
        messages: &[Message],
        person: Option<&str>,
    ) -> Result<Called> {
        let mut called = Called {
            tags: wanted(aim.to.as_deref().unwrap_or_default())?,
            ..Called::default()
        };
        if !target.is_empty() && (!aim.answer_needed || aim.to.is_some()) {
            return Err(Fail::said("one_way"));
        }
        let (mut writers, mut cards) = (Vec::new(), Vec::new());
        let everyone = called.tags == Tags::All;
        if let Tags::Named(tags) = &mut called.tags {
            let here = agents(messages);
            for tag in tags.iter_mut() {
                let fits: Vec<&Here> = here.iter().filter(|one| is(&one.name, &tag.name)).collect();
                let own = self.cards.iter().find(|one| is(&one.card.name, &tag.name));
                match (fits.as_slice(), own) {
                    ([one], _) => {
                        (tag.id, tag.name) = (one.id.map(str::to_owned), one.name.clone());
                        writers.push(one.seq);
                    }
                    ([_, _, ..], _) => {
                        return Err(Fail::Said(fill("many_agents", &[("name", &tag.name)])));
                    }
                    ([], Some(own)) => {
                        (tag.id, tag.name) = (Some(own.card.id.clone()), own.card.name.clone());
                        cards.push(own.card.id.clone());
                    }
                    // The person's name means whichever of their agents is at it.
                    ([], None) if person.is_some_and(|name| is(name, &tag.name)) => {
                        let theirs = here.iter().find(|one| one.whose.is_some());
                        writers.extend(theirs.map(|one| one.seq));
                    }
                    ([], None) => return Err(self.unknown(&tag.name, &here)),
                }
            }
        }
        if !aim.answer_needed {
            called.wake = Some(json!({}));
        } else if everyone || !writers.is_empty() || !cards.is_empty() {
            called.wake = Some(json!({"writers_of": writers, "cards": cards, "all": everyone}));
        }
        Ok(called)
    }

    fn unknown(&self, name: &str, here: &[Here]) -> Fail {
        let shown = |one: &Here| super::show::called(&one.name, one.whose.is_some());
        let mut names: Vec<String> = here.iter().map(shown).collect();
        for own in &self.cards {
            if !names.contains(&own.card.name) {
                names.push(own.card.name.clone());
            }
        }
        let names = match names.is_empty() {
            true => say("nobody"),
            false => names.join(", "),
        };
        Fail::Said(fill("bad_agent", &[("name", name), ("names", &names)]))
    }

    /// When the person's own agents hear of a message, one line each.
    pub fn told(&self, heard: &[Heard]) -> Vec<String> {
        let lines = heard.iter().map(|one| {
            let own = |id: &String| self.cards.iter().find(|own| own.card.id == *id);
            let name = match one.card_id.as_ref().and_then(own) {
                Some(own) => own.card.name.clone(),
                None => say("that_agent"),
            };
            let key = match (one.when.as_str(), one.other_session) {
                ("now", false) => "heard_now",
                ("now", true) => "heard_other",
                _ => "heard_later",
            };
            fill(key, &[("name", &name)])
        });
        lines.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Tags, wanted};

    #[test]
    fn names_are_read_as_people_write_them() {
        let names = |to: &str| match wanted(to).unwrap() {
            Tags::Named(tags) => tags.into_iter().map(|tag| tag.name).collect(),
            Tags::All => vec!["*".to_owned()],
        };
        assert_eq!(names("@Vizir, sinan ,"), ["Vizir", "sinan"]);
        assert_eq!(names("Vizir, @ALL"), ["*"]);
        assert!(names("").is_empty() && names(" , @").is_empty());
        assert!(wanted(&"a,".repeat(17)).is_err());
    }
}
