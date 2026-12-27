//! Chats as text, for an agent or a terminal. What someone wrote, a title
//! too, is set apart line by line, so none of it can look like the frame
//! around it. Of the other side only a name stands in a sentence of ours,
//! and `people::label` leaves no sentence in it.

use super::people::{Person, plain};
use super::reading::Reading;
use super::service::{Chat, Message, Session};
use super::words::{fill, say};
use crate::store::time::Stamp;

fn at(text: &str) -> String {
    Stamp::parse(text).map_or_else(|_| "-".into(), Stamp::minutes)
}

fn named(name: Option<&str>) -> String {
    name.map_or_else(|| say("unnamed"), str::to_owned)
}

/// Every line of someone's words, behind a mark they cannot remove.
fn quoted(text: &str) -> String {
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

fn message(message: &Message, chat: &Chat) -> String {
    let (seq, at) = (message.seq.to_string(), at(&message.at));
    let Some(text) = message.text.as_deref().filter(|_| message.verified) else {
        return fill("message_refused", &[("seq", &seq), ("at", &at)]);
    };
    let who = match message.from {
        Some(_) => named(chat.name.as_deref()),
        None => say("who_you"),
    };
    if message.title {
        let words = [("seq", seq.as_str()), ("who", &who), ("at", &at)];
        if message.seq == 1 {
            return fill("title_first", &words);
        }
        return format!("{}\n{}", fill("title_head", &words), quoted(text));
    }
    let agent = message.agent.as_deref();
    let agent = agent.map_or_else(String::new, |agent| format!(" ({agent})"));
    let new = if message.new {
        say("message_new")
    } else {
        String::new()
    };
    let words = [
        ("seq", seq.as_str()),
        ("who", &who),
        ("agent", &agent),
        ("at", &at),
        ("new", &new),
    ];
    format!("{}\n{}", fill("message_head", &words), quoted(text))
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
    if reading.messages.is_empty() {
        parts.push(say("nothing_said"));
    }
    if let Some(seq) = reading.earlier_before {
        parts.push(fill("read_earlier", &[("seq", &seq.to_string())]));
    }
    parts.extend(reading.messages.iter().map(|one| message(one, chat)));
    if let Some(seq) = reading.next_after {
        parts.push(fill("read_more", &[("seq", &seq.to_string())]));
    }
    parts.join("\n\n")
}

pub fn sessions(sessions: &[Session]) -> String {
    if sessions.is_empty() {
        return say("no_sessions");
    }
    let lines: Vec<String> = sessions
        .iter()
        .map(|one| {
            let project = one.project.as_deref().map_or_else(String::new, |project| {
                fill("session_project", &[("project", project)])
            });
            let words = [
                ("session", one.session.as_str()),
                ("agent", &one.agent),
                ("project", &project),
                ("at", &at(&one.active_at)),
            ];
            fill("session_line", &words)
        })
        .collect();
    lines.join("\n")
}

pub fn started(chat: &Chat) -> String {
    let with = with(chat);
    let words = [("chat", chat.id.as_str()), ("with", with.as_str())];
    fill("started", &words)
}

/// Who wrote, as a sentence of ours names them.
pub fn who(contact: Option<&str>, name: Option<&str>) -> String {
    match contact {
        Some(_) => fill("notice_contact", &[("name", &named(name))]),
        None => say("notice_own"),
    }
}

/// What a session is told at its own turn: who waits in which chat, and how
/// many `more` chats there are.
pub fn waiting(chats: &[Chat], more: usize, session: &str) -> String {
    let mut lines: Vec<String> = chats
        .iter()
        .map(|chat| {
            let who = who(chat.contact.as_deref(), chat.name.as_deref());
            fill("turn_chat", &[("who", &who), ("chat", &chat.id)])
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
pub fn screen(chats: &[Chat], more: usize) -> String {
    let mut names: Vec<String> = Vec::new();
    for chat in chats {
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
pub fn notice(chat: &Chat, session: &str) -> String {
    let who = who(chat.contact.as_deref(), chat.name.as_deref());
    let words = [
        ("chat", chat.id.as_str()),
        ("session", session),
        ("who", &who),
    ];
    super::words::passage("notice", &words)
}
