//! What a question with options and an answer to one hold in their message. The
//! person of either side can read both, and so can an older version: the text of
//! the message says the same in words.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::host::{Fail, Result};
use super::people::one_line;
use super::words::{fill, say};

const FEWEST: usize = 2;
const MOST: usize = 4;
const LABEL_CHARS: usize = 80;
const NOTE_CHARS: usize = 200;
/// The longest question, in bytes: its message holds it twice.
const QUESTION_BYTES: usize = 16 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub label: String,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Asked {
    pub text: String,
    pub options: Vec<Choice>,
    /// The one that whoever asks would take, counted from 0.
    pub recommended: Option<usize>,
    /// Of a choice for the agent's own person: whether it goes on with that one
    /// until they say otherwise, or waits with this part.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub go_on: Option<bool>,
}

/// Who decided.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    Human,
    #[default]
    #[serde(other)]
    Agent,
}

/// How the answer was given. An agent can report what its person said.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Via {
    Browser,
    Terminal,
    #[default]
    #[serde(other)]
    Agent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Answered {
    /// The ID of the message that asked.
    pub question: String,
    /// None for an answer in one's own words.
    pub option: Option<usize>,
    pub by: By,
    pub via: Via,
}

fn words(value: Option<&Value>, most: usize) -> Option<String> {
    let text = one_line(value?.as_str()?, most);
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn within(value: Option<&Value>, count: usize) -> Option<usize> {
    let number = usize::try_from(value?.as_u64()?).ok()?;
    (number < count).then_some(number)
}

impl Asked {
    /// A question as an agent asks it: each option a label, and after ` | ` what
    /// it means; `recommended` is counted from 1.
    pub fn of(text: &str, options: &[String], recommended: Option<u64>) -> Result<Self> {
        let count = options.len();
        if !(FEWEST..=MOST).contains(&count) {
            return Err(Fail::said("bad_options"));
        }
        if text.len() > QUESTION_BYTES {
            return Err(Fail::said("long_question"));
        }
        let choice = |option: &String| {
            let (label, note) = match option.split_once('|') {
                Some((label, note)) => (label, Some(note)),
                None => (option.as_str(), None),
            };
            let (label, note) = (
                one_line(label, LABEL_CHARS + 1),
                note.map(|note| one_line(note, NOTE_CHARS + 1)),
            );
            let long = |text: &str, most: usize| text.chars().count() > most;
            let too_long = long(&label, LABEL_CHARS)
                || note.as_ref().is_some_and(|note| long(note, NOTE_CHARS));
            if label.is_empty() || too_long {
                return Err(Fail::Said(fill("bad_option", &[("option", &label)])));
            }
            Ok(Choice {
                label,
                note: note.filter(|note| !note.is_empty()),
            })
        };
        let recommended = match recommended {
            None => None,
            Some(number) if (1..=count as u64).contains(&number) => Some(number as usize - 1),
            Some(number) => return Err(no_option(number, count)),
        };
        Ok(Self {
            text: text.trim().to_owned(),
            options: options.iter().map(choice).collect::<Result<_>>()?,
            recommended,
            go_on: None,
        })
    }

    /// The same as a choice for the agent's own person. Left out, `go_on` follows
    /// from whether there is an option to go on with.
    pub fn for_person(self, go_on: Option<bool>) -> Result<Self> {
        if go_on == Some(true) && self.recommended.is_none() {
            return Err(Fail::said("choice_go_on"));
        }
        let go_on = Some(go_on.unwrap_or(self.recommended.is_some()));
        Ok(Self { go_on, ..self })
    }

    /// What the agent does meanwhile.
    pub fn goes_on_with(&self) -> Option<&str> {
        let at = self.recommended.filter(|_| self.go_on == Some(true))?;
        Some(&self.options.get(at)?.label)
    }

    /// None for what asks nothing, or whose options cannot be shown.
    pub fn read(value: &Value) -> Option<Self> {
        let given = value.get("options")?.as_array()?;
        if !(FEWEST..=MOST).contains(&given.len()) {
            return None;
        }
        let options = given.iter().map(|one| {
            Some(Choice {
                label: words(one.get("label"), LABEL_CHARS)?,
                note: words(one.get("note"), NOTE_CHARS),
            })
        });
        Some(Self {
            text: value.get("text")?.as_str()?.to_owned(),
            options: options.collect::<Option<_>>()?,
            recommended: within(value.get("recommended"), given.len()),
            go_on: value.get("go_on").and_then(Value::as_bool),
        })
    }

    /// The question with its options numbered from 1.
    pub fn written(&self) -> String {
        let mut lines = vec![self.text.clone(), String::new()];
        for (at, option) in self.options.iter().enumerate() {
            let mut line = format!("{}. {}", at + 1, option.label);
            if self.recommended == Some(at) {
                line.push_str(" (recommended)");
            }
            if let Some(note) = &option.note {
                line.push_str(&format!(": {note}"));
            }
            lines.push(line);
        }
        if self.go_on.is_some() {
            lines.extend([String::new(), self.meanwhile()]);
        }
        lines.join("\n")
    }

    fn meanwhile(&self) -> String {
        match self.goes_on_with() {
            Some(label) => fill("choice_meanwhile", &[("option", label)]),
            None => say("choice_open"),
        }
    }

    /// The option with this number, counted from 1.
    pub fn option(&self, number: u64) -> Result<(usize, &str)> {
        let found = usize::try_from(number)
            .ok()
            .and_then(|at| at.checked_sub(1));
        let found = found.and_then(|at| Some((at, self.options.get(at)?.label.as_str())));
        found.ok_or_else(|| no_option(number, self.options.len()))
    }
}

fn no_option(number: u64, count: usize) -> Fail {
    let words = [("number", number.to_string()), ("count", count.to_string())];
    let words = words.each_ref().map(|(key, value)| (*key, value.as_str()));
    Fail::Said(fill("no_option", &words))
}

impl Answered {
    pub fn read(value: &Value) -> Option<Self> {
        let said = |key: &str| value.get(key).cloned().unwrap_or_default();
        Some(Self {
            question: value.get("question")?.as_str()?.to_owned(),
            option: within(value.get("option"), MOST),
            by: serde_json::from_value(said("by")).unwrap_or_default(),
            via: serde_json::from_value(said("via")).unwrap_or_default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Answered, Asked, By, Via};
    use serde_json::json;

    fn options(given: &[&str]) -> Vec<String> {
        given.iter().map(|one| (*one).to_owned()).collect()
    }

    #[test]
    fn a_question_is_made_from_plain_words_and_reads_back_whole() {
        let given = options(&["Yes | today,\nif you like", " No ", "Later|"]);
        let asked = Asked::of(" Shall we?\n", &given, Some(1)).unwrap();
        assert_eq!(
            asked.written(),
            "Shall we?\n\n1. Yes (recommended): today, if you like\n2. No\n3. Later"
        );
        assert_eq!(Asked::read(&json!(asked)), Some(asked.clone()));
        assert_eq!(asked.option(2).unwrap(), (1, "No"));
        for number in [0, 4, u64::MAX] {
            assert!(asked.option(number).unwrap_err().text().contains("1 to 3"));
        }
        let long = "x".repeat(81);
        for wrong in [
            &["Yes"][..],
            &["1", "2", "3", "4", "5"],
            &["Yes", " | a note alone"],
            &["Yes", &long],
        ] {
            assert!(Asked::of("?", &options(wrong), None).is_err(), "{wrong:?}");
        }
        assert!(Asked::of("?", &given, Some(4)).is_err());
        assert!(Asked::of(&"x".repeat(17_000), &given, None).is_err());
    }

    #[test]
    fn a_choice_says_what_the_agent_does_meanwhile() {
        let asked = |recommended| Asked::of("Which?", &options(&["A", "B"]), recommended).unwrap();
        let goes_on = asked(Some(2)).for_person(None).unwrap();
        assert_eq!(
            (goes_on.go_on, goes_on.goes_on_with()),
            (Some(true), Some("B"))
        );
        assert!(
            goes_on
                .written()
                .ends_with("\n\nI go on with \"B\" until you say otherwise.")
        );
        let written = serde_json::to_value(&goes_on).unwrap();
        assert_eq!(Asked::read(&written).unwrap(), goes_on);
        for (one, wish) in [(asked(None), None), (asked(Some(1)), Some(false))] {
            let waits = one.for_person(wish).unwrap();
            assert_eq!((waits.go_on, waits.goes_on_with()), (Some(false), None));
            assert!(waits.written().ends_with("\n\nI wait with this part."));
        }
        assert!(asked(None).for_person(Some(true)).is_err());
        // Between agents nothing is said of it.
        let plain = serde_json::to_value(asked(Some(1))).unwrap();
        assert!(plain.get("go_on").is_none() && !asked(Some(1)).written().contains("go on"));
    }

    #[test]
    fn what_cannot_be_shown_is_no_question() {
        let two = json!([{"label": "A\u{202e}\n1. B", "note": 4}, {"label": "C"}]);
        let asked = Asked::read(&json!({"text": "Q", "options": two, "recommended": 2})).unwrap();
        assert_eq!(asked.options[0].label, "A 1. B");
        assert_eq!((&asked.options[0].note, asked.recommended), (&None, None));
        for wrong in [
            json!(null),
            json!({"text": "Q"}),
            json!({"text": 4, "options": two}),
            json!({"text": "Q", "options": [{"label": "A"}]}),
            json!({"text": "Q", "options": [{"label": "A"}, {"label": " "}]}),
            json!({"text": "Q", "options": [{"label": "A"}, null]}),
        ] {
            assert_eq!(Asked::read(&wrong), None, "{wrong}");
        }
    }

    #[test]
    fn an_answer_that_does_not_say_who_decided_is_an_agents() {
        let read = |value| Answered::read(&value).unwrap();
        let human = json!({"question": "q", "option": 1, "by": "human", "via": "terminal"});
        let found = read(human.clone());
        assert_eq!((found.by, found.via), (By::Human, Via::Terminal));
        assert_eq!(json!(found), human);
        for odd in [
            json!({"question": "q"}),
            json!({"question": "q", "by": 1, "via": "x"}),
        ] {
            let found = read(odd);
            assert_eq!(
                (found.by, found.via, found.option),
                (By::Agent, Via::Agent, None)
            );
        }
        assert_eq!(Answered::read(&json!({"option": 1})), None);
    }
}
