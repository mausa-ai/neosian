//! Questions as text for an agent: what is asked stands behind the same mark
//! as every other message, and below it where the question is.

use super::asking::{Open, Questions, State};
use super::question::By;
use super::service::Message;
use super::show::{at, called, named, quoted};
use super::words::{fill, say};

/// What a message says: a question with its options as they can be chosen, and
/// not as its text repeats them for older versions.
pub fn words(message: &Message) -> Option<String> {
    let text = message.text.as_deref().filter(|_| message.verified)?;
    Some(match &message.question {
        Some(asked) => quoted(&asked.written()),
        None => quoted(text),
    })
}

/// In the head of the answer that closed a question: that a person decided it,
/// where the host does not say already that they wrote it themself. Of the other
/// side it is only what they say.
pub fn decided(message: &Message, person: &str) -> String {
    let human = |one: &super::question::Answered| one.by == By::Human;
    let theirs = message.from.is_some();
    match message.answer.as_ref().is_some_and(human) && !message.human {
        true if message.closes.is_none() => String::new(),
        true if theirs => fill("by_claim", &[("person", person)]),
        true => fill("by_decision", &[("person", person)]),
        false => String::new(),
    }
}

/// Below a question: where it is and what its reader can do. `person` is who
/// decides for the agent that was asked, by name or as "your user".
pub fn standing(message: &Message, chat: &str, person: &str) -> Option<String> {
    let state = message.state.as_ref()?;
    let asked = state.yours && !state.for_you;
    let since = state.passed_at.as_deref().map(at).unwrap_or_default();
    let seq = state.seq.to_string();
    let words = [("chat", chat), ("seq", &seq)];
    Some(match (state.state.as_str(), asked) {
        ("none", _) => say("question_none"),
        ("open" | "passed_on", false) if !state.for_you => say("question_elsewhere"),
        ("open", true) => say("question_open"),
        ("open", false) => fill("question_waits", &words),
        ("passed_on", true) => fill("question_with", &[("person", person), ("at", &since)]),
        ("passed_on", false) => fill(
            "question_yours",
            &[words[0], words[1], ("at", since.as_str())],
        ),
        ("answered", _) => answered(state),
        ("taken_back", _) => say("question_back"),
        _ => return None,
    })
}

fn answered(state: &State) -> String {
    let seq = state.answer_seq.map(|seq| seq.to_string());
    let seq = seq.unwrap_or_else(|| "-".into());
    fill("question_answered", &[("seq", &seq)])
}

/// Who asked, by the card in the message or by whose agent it is.
pub fn asker(one: &Open) -> String {
    let (theirs, person) = (one.contact.is_some(), named(one.name.as_deref()));
    let theirs = theirs && one.message.from.is_some();
    match &one.message.card {
        Some(card) => called(&card.name, theirs),
        None if theirs => fill("notice_contact", &[("name", &person)]),
        None => say("notice_own"),
    }
}

/// Who decides for the agents on the other side of a question.
pub fn decides(contact: Option<&str>, name: Option<&str>) -> String {
    match contact {
        Some(_) => named(name),
        None => say("your_user"),
    }
}

fn line(one: &Open) -> Option<String> {
    let person = decides(one.contact.as_deref(), one.name.as_deref());
    let with = match one.contact {
        Some(_) => fill("chat_with", &[("name", &person)]),
        None => say("chat_own"),
    };
    let (seq, when) = (one.message.seq.to_string(), at(&one.message.at));
    let words = [
        ("seq", seq.as_str()),
        ("chat", &one.chat),
        ("with", &with),
        ("who", &asker(one)),
        ("at", &when),
    ];
    let state = standing(&one.message, &one.chat, &person)?;
    let said = self::words(&one.message)?;
    Some(format!(
        "{}\n{said}\n{state}",
        fill("question_line", &words)
    ))
}

pub fn open(found: &Questions) -> String {
    let mut parts = Vec::new();
    for (key, list) in [
        ("questions_waiting", &found.waiting),
        ("questions_asked", &found.asked),
    ] {
        let lines: Vec<String> = list.iter().filter_map(line).collect();
        if !lines.is_empty() {
            parts.push(say(key));
            parts.extend(lines);
        }
    }
    if parts.is_empty() {
        return say("no_questions");
    }
    parts.join("\n\n")
}
