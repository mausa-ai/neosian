//! Chats as text, for an agent or a terminal. What someone wrote, a title
//! too, is set apart line by line, so none of it can look like the frame
//! around it. Of the other side only a name stands in a sentence of ours,
//! and `people::label` leaves no sentence in it.

use super::card::{COLOURS, FIGURE};
use super::cards::Own;
use super::envelope::{Tag, Tags};
use super::people::{Person, plain};
use super::pictures;
use super::reading::Reading;
use super::service::{Chat, Message, Session};
use super::show_questions;
use super::words::{fill, say};
use crate::store::time::Stamp;

/// How many names a message's head shows.
const NAMED: usize = 3;

pub(super) fn at(text: &str) -> String {
    Stamp::parse(text).map_or_else(|_| "-".into(), Stamp::minutes)
}

pub(super) fn named(name: Option<&str>) -> String {
    name.map_or_else(|| say("unnamed"), str::to_owned)
}

/// Every line of someone's words, behind a mark they cannot remove.
pub(super) fn quoted(text: &str) -> String {
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| format!("  | {}", plain(line)).trim_end().to_owned())
        .collect();
    lines.join("\n")
}

pub fn contacts(people: &[Person]) -> String {
    if people.is_empty() {
        return say("no_contacts");
    }
    let lines: Vec<String> = people
        .iter()
        .map(|person| {
            let state = match person.state.as_str() {
                "paused" => say("contact_paused"),
                "blocked" => say("contact_blocked"),
                _ if person.current().is_err() => say("contact_changed"),
                _ if !person.receiving => say("contact_unavailable"),
                _ => String::new(),
            };
            let name = named(person.name.as_deref());
            fill(
                "contact_line",
                &[("id", &person.id), ("state", &state), ("name", &name)],
            )
        })
        .collect();
    lines.join("\n")
}

fn with(chat: &Chat) -> String {
    if chat.contact.is_none() {
        return say("chat_own");
    }
    fill("chat_with", &[("name", &named(chat.name.as_deref()))])
}

fn title(chat: &Chat) -> String {
    let untitled = || format!("  {}", say("untitled"));
    chat.title.as_deref().map_or_else(untitled, quoted)
}

pub fn chats(chats: &[Chat], more: bool) -> String {
    if chats.is_empty() {
        return say("no_chats");
    }
    let mut lines: Vec<String> = chats
        .iter()
        .map(|chat| {
            let count = chat.unread.to_string();
            let unread = match chat.unread {
                0 => String::new(),
                _ => fill("chat_unread", &[("count", &count)]),
            };
            let words = [
                ("id", chat.id.as_str()),
                ("with", &with(chat)),
                ("unread", &unread),
                ("at", &at(&chat.last_at)),
            ];
            format!("{}\n{}", fill("chat_line", &words), title(chat))
        })
        .collect();
    if more {
        lines.push(say("more_chats"));
    }
    lines.join("\n")
}

/// An agent's name. What a contact calls theirs is their word: it stands in
/// quotation marks, which `people::label` leaves out of the name itself.
pub fn called(name: &str, theirs: bool) -> String {
    match theirs {
        true => format!("\"{name}\""),
        false => name.to_owned(),
    }
}

/// The person on whose side a message was written.
fn person(message: &Message, reading: &Reading) -> String {
    match message.from {
        Some(_) => named(reading.chat.name.as_deref()),
        None => say("your_user"),
    }
}

/// Who wrote a message, and what stands behind the name in parentheses.
fn writer(message: &Message, reading: &Reading) -> (String, String) {
    let person = person(message, reading);
    if message.human {
        return (person, say("by_human"));
    }
    let agent = message.agent.as_deref();
    let Some(card) = &message.card else {
        let who = match message.from {
            Some(_) => person,
            None => say("who_you"),
        };
        let agent = agent.map_or_else(String::new, |agent| format!(" ({agent})"));
        return (who, agent);
    };
    let theirs = message.from.is_some();
    let you = match !theirs && reading.me.as_ref() == Some(&card.id) {
        true => say("by_you"),
        false => String::new(),
    };
    let mut runs = String::new();
    if let Some(program) = card.program.as_deref().or(agent) {
        runs = format!(", {program}");
        if let Some(model) = &card.model {
            runs.push_str(&fill("by_model", &[("model", model)]));
        }
    }
    let words = [("you", &*you), ("person", &*person), ("runs", &*runs)];
    (called(&card.name, theirs), fill("by_card", &words))
}

/// What it answers and whom it is for.
fn aimed(message: &Message, reading: &Reading) -> String {
    let answers = match (message.answers, &message.reply_to) {
        (Some(seq), _) => fill("answers", &[("seq", &seq.to_string())]),
        (None, Some(_)) => say("answers_earlier"),
        (None, None) => String::new(),
    };
    let names = match &message.tags {
        Tags::All => say("for_all"),
        Tags::Named(tags) => {
            let me = |tag: &&Tag| tag.id.is_some() && tag.id == reading.me;
            let (own, others): (Vec<&Tag>, Vec<&Tag>) = tags.iter().partition(me);
            let mut names: Vec<String> = own.iter().take(1).map(|_| say("for_you")).collect();
            let theirs = message.from.is_some();
            let shown = others.iter().take(NAMED);
            names.extend(shown.map(|tag| called(&tag.name, theirs)));
            if let Some(more @ 1..) = others.len().checked_sub(NAMED) {
                names.push(fill("for_more", &[("count", &more.to_string())]));
            }
            names.join(" and ")
        }
    };
    if names.is_empty() {
        return answers;
    }
    format!("{answers}{}", fill("for_names", &[("names", &names)]))
}

fn message(message: &Message, reading: &Reading) -> String {
    let (seq, at) = (message.seq.to_string(), at(&message.at));
    let Some(said) = show_questions::words(message) else {
        return fill("message_refused", &[("seq", &seq), ("at", &at)]);
    };
    let (who, by) = writer(message, reading);
    if message.title {
        let words = [("seq", seq.as_str()), ("who", &who), ("at", &at)];
        if message.seq == 1 {
            return fill("title_first", &words);
        }
        return format!("{}\n{said}", fill("title_head", &words));
    }
    let new = if message.new {
        say("message_new")
    } else {
        String::new()
    };
    let words = [
        ("seq", seq.as_str()),
        ("who", &who),
        ("agent", &by),
        ("at", &at),
        (
            "aimed",
            &format!(
                "{}{}",
                aimed(message, reading),
                show_questions::decided(message, &person(message, reading))
            ),
        ),
        ("new", &new),
    ];
    let head = fill("message_head", &words);
    let (contact, name) = (&reading.chat.contact, &reading.chat.name);
    let person = show_questions::decides(contact.as_deref(), name.as_deref());
    let mut lines = vec![head, said];
    lines.extend(pictures::told(
        &message.pictures,
        &reading.chat.id,
        message.seq,
    ));
    lines.extend(show_questions::standing(message, &reading.chat.id, &person));
    lines.join("\n")
}

pub fn reading(reading: &Reading) -> String {
    let chat = &reading.chat;
    let whose = match chat.contact {
        Some(_) => fill("information", &[("who", &named(chat.name.as_deref()))]),
        None => say("own_information"),
    };
    let words = [
        ("id", chat.id.as_str()),
        ("with", &with(chat)),
        ("whose", &whose),
    ];
    let mut parts = vec![format!("{}\n{}", fill("chat_head", &words), title(chat))];
    if let Some(board) = &chat.board {
        let words = [("board", super::boards::short(board))];
        parts.push(super::words::board::fill("of_chat", &words));
    }
    if reading.messages.is_empty() {
        parts.push(say("nothing_said"));
    }
    if let Some(seq) = reading.earlier_before {
        parts.push(fill("read_earlier", &[("seq", &seq.to_string())]));
    }
    parts.extend(reading.messages.iter().map(|one| message(one, reading)));
    if let Some(seq) = reading.next_after {
        parts.push(fill("read_more", &[("seq", &seq.to_string())]));
    }
    parts.join("\n\n")
}

fn placed(program: &str, project: Option<&str>) -> String {
    let project = project.map_or_else(String::new, |project| {
        fill("session_project", &[("project", project)])
    });
    format!("{program}{project}")
}

fn does(state: Option<&str>) -> String {
    match state {
        Some("working") => say("does_work"),
        Some("waiting") => say("does_wait"),
        Some("idle") => say("does_nothing"),
        _ => String::new(),
    }
}

/// The sessions that listen, and the agents of which none does.
pub fn sessions(sessions: &[Session], cards: &[Own]) -> String {
    let mut lines: Vec<String> = sessions
        .iter()
        .map(|one| {
            let name = one.name.as_deref();
            let name = name.map_or_else(String::new, |name| format!("{name}: "));
            let words = [
                ("name", name.as_str()),
                ("session", &one.session),
                ("place", &placed(&one.agent, one.project.as_deref())),
                ("does", &does(one.state.as_deref())),
                ("at", &at(&one.active_at)),
            ];
            fill("session_line", &words)
        })
        .collect();
    if lines.is_empty() {
        lines.push(say("no_sessions"));
    }
    for own in cards {
        let name = own.card.name.as_str();
        if !sessions.iter().any(|one| one.name.as_deref() == Some(name)) {
            let mut line = fill("agent_line", &[("name", name), ("places", &places(own))]);
            if let Some(last) = &own.last_here {
                line.push_str(&fill("agent_last", &[("at", &at(last))]));
            }
            lines.push(line);
        }
    }
    lines.join("\n")
}

fn places(own: &Own) -> String {
    let places = own.places.iter();
    let places = places.map(|one| placed(&one.program, one.project.as_deref()));
    places.collect::<Vec<_>>().join(", ")
}

/// An agent's own card, with `choices` when it did not say what to change.
pub fn card(own: &Own, choices: bool) -> String {
    let card = &own.card;
    let colour = match card.colour.as_str() {
        "" => card.robot.get(COLOURS[0]).map_or("-", String::as_str),
        colour => colour,
    };
    let mut lines = vec![fill(
        "card_head",
        &[
            ("name", card.name.as_str()),
            ("colour", colour),
            ("places", &places(own)),
        ],
    )];
    let figure = card.figure.iter();
    let figure: Vec<String> = figure
        .map(|(part, word)| format!("{part}={word}"))
        .collect();
    lines.push(match figure.as_slice() {
        [] => say("card_no_figure"),
        figure => fill("card_figure", &[("figure", &figure.join(", "))]),
    });
    if choices {
        lines.push(say("card_change"));
        lines.extend(FIGURE.map(|(part, words)| format!("  {part}: {}", words.join(", "))));
    }
    lines.join("\n")
}

pub fn started(chat: &Chat) -> String {
    let with = with(chat);
    let words = [("chat", chat.id.as_str()), ("with", with.as_str())];
    fill("started", &words)
}

/// Who wrote, as a sentence of ours names them.
pub fn who(chat: &Chat, message: &Message) -> String {
    let card = message.card.as_ref().map(|card| card.name.as_str());
    let theirs = message.from.is_some();
    let agent = called(card.unwrap_or_default(), theirs);
    let words = [("name", &*named(chat.name.as_deref())), ("agent", &*agent)];
    let key = match (theirs, message.human, card) {
        (true, true, _) => "notice_person",
        (true, false, Some(_)) => "notice_contact_card",
        (true, false, None) => "notice_contact",
        (false, true, _) => "notice_user",
        (false, false, Some(_)) => "notice_own_card",
        (false, false, None) => "notice_own",
    };
    fill(key, &words)
}

/// What they did, in the same sentence: a question waits for one answer.
pub fn did(message: &Message, wrote: &str) -> String {
    say(match message.question {
        Some(_) => "did_ask",
        None => wrote,
    })
}

/// What a session is told at its own turn: who waits in which chat, and how
/// many `more` chats there are.
pub fn waiting(chats: &[(Chat, Message)], more: usize, session: &str) -> String {
    let mut lines: Vec<String> = chats
        .iter()
        .map(|(chat, message)| {
            fill(
                "turn_chat",
                &[
                    ("who", &who(chat, message)),
                    ("did", &did(message, "did_write_in")),
                    ("chat", &chat.id),
                ],
            )
        })
        .collect();
    if more > 0 {
        lines.push(fill("turn_more", &[("count", &more.to_string())]));
    }
    let words = [("chats", lines.join("\n")), ("session", session.to_owned())];
    let words = words.each_ref().map(|(key, value)| (*key, value.as_str()));
    super::words::passage("turn", &words)
}

/// The same for the person, in one line on their screen.
pub fn screen(chats: &[(Chat, Message)], more: usize) -> String {
    let mut names: Vec<String> = Vec::new();
    for (chat, _) in chats {
        let name = match chat.contact {
            Some(_) => named(chat.name.as_deref()),
            None => say("screen_own"),
        };
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let more = match more {
        0 => String::new(),
        _ => fill("screen_more", &[("count", &more.to_string())]),
    };
    fill("screen", &[("names", &names.join(", ")), ("more", &more)])
}

/// What a session is told when a message arrives: who and where, never the
/// words. A title is the other side's words too, and `session` is this
/// machine's own name for the session, never what a host said.
/// `named`: whether it says whom it is for, or the host only picked the session.
pub fn notice(chat: &Chat, message: &Message, (session, named): (&str, bool)) -> String {
    let wrote = if named { "did_write" } else { "did_write_open" };
    let (who, did) = (who(chat, message), did(message, wrote));
    let words = [
        ("did", did.as_str()),
        ("chat", chat.id.as_str()),
        ("session", session),
        ("who", &who),
    ];
    let text = super::words::passage("notice", &words);
    match named {
        true => text,
        false => format!("{text}\n{}", super::words::passage("notice_open", &[])),
    }
}
