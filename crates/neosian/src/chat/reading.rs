//! Reading a chat: the unread part with a little before it, in answers small
//! enough for an agent, marked as read only as far as it was shown.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::envelope::Tags;
use super::host::Result;
use super::service::{Chat, Chats, Message, StoredMessage};
use crate::store::time::Stamp;

/// How much of a chat one answer shows, in characters. A message is never cut.
const SHOWN_CHARS: usize = 40_000;
/// Read messages shown ahead of the unread ones, for context.
const BEFORE_UNREAD: usize = 3;
/// How much of a chat is looked at around the message of a notice.
const AROUND: usize = 20;
/// The host takes a message only while its signed time is within ten minutes
/// of its own, so two machines of one person are at most this far apart.
const APART_MICROS: i64 = 20 * 60 * 1_000_000;

#[derive(Deserialize)]
struct Page {
    messages: Vec<StoredMessage>,
    more: bool,
}

#[derive(Serialize)]
pub struct Reading {
    pub chat: Chat,
    pub messages: Vec<Message>,
    /// Read again after this message for the rest.
    pub next_after: Option<u64>,
    /// Read again before this message for what came earlier.
    pub earlier_before: Option<u64>,
    /// The reader's own card.
    #[serde(skip)]
    pub me: Option<String>,
}

pub struct Window {
    pub after: Option<u64>,
    pub before: Option<u64>,
    pub limit: usize,
}

/// A host can serve a genuine message a second time, or an old one as new.
/// Its signature holds, so its ID and its signed time give it away.
pub(super) fn refuse_repeats(messages: &mut [Message]) {
    let mut seen = BTreeSet::new();
    let mut newest: BTreeMap<Option<String>, i64> = BTreeMap::new();
    for message in messages {
        let Some(id) = message.id.clone() else {
            continue;
        };
        let at = Stamp::parse(&message.at).map(Stamp::instant);
        let last = newest.entry(message.from.clone()).or_insert(i64::MIN);
        match at {
            Ok(at) if at.saturating_add(APART_MICROS) >= *last && seen.insert(id) => {
                *last = at.max(*last);
            }
            _ => message.refuse(),
        }
    }
}

impl Message {
    fn refuse(&mut self) {
        (self.id, self.from, self.text, self.agent) = (None, None, None, None);
        (self.card, self.project, self.reply_to) = (None, None, None);
        (self.verified, self.title, self.human) = (false, false, false);
        self.tags = Tags::default();
        (self.question, self.answer, self.entry) = (None, None, None);
        self.pictures.clear();
    }
}

impl Chats {
    /// A page as the host serves it, each message verified by itself alone.
    pub(super) fn served(&self, chat: &Chat, window: &Window) -> Result<(Vec<Message>, bool)> {
        let mut path = format!("chats/{}/messages?limit={}", chat.id, window.limit);
        if let Some(after) = window.after {
            path.push_str(&format!("&after={after}"));
        }
        if let Some(before) = window.before {
            path.push_str(&format!("&before={before}"));
        }
        let page: Page = self.host.get(&self.me.asking(&self.host.names, &path))?;
        let contact = chat.contact.as_deref();
        let open = |one| self.opened(&chat.id, contact, one).0;
        Ok((page.messages.iter().map(open).collect(), page.more))
    }

    pub(super) fn page(&self, chat: &Chat, window: &Window) -> Result<(Vec<Message>, bool)> {
        let (mut messages, more) = self.served(chat, window)?;
        refuse_repeats(&mut messages);
        let numbers: BTreeMap<String, u64> = messages
            .iter()
            .filter_map(|one| Some((one.id.clone()?, one.seq)))
            .collect();
        for message in &mut messages {
            let answered = message.reply_to.as_ref();
            message.answers = answered.and_then(|id| numbers.get(id)).copied();
        }
        Ok((messages, more))
    }

    /// Read a chat and mark what is shown as read: from the first unread
    /// message when nothing else is asked for. The session that reads takes
    /// the chat over: the next message in it goes there first.
    pub fn read(&self, id: &str, window: &Window) -> Result<Reading> {
        let chat = self.chat(id)?;
        let mut after = window.after;
        if let (None, None, Some(first)) = (after, window.before, chat.first_unread) {
            // At least one of the page is new, however short it is.
            let before = BEFORE_UNREAD.min(window.limit.saturating_sub(1));
            after = Some(first.saturating_sub(1 + before as u64));
        }
        let (found, more) = self.page(&chat, &Window { after, ..*window })?;
        let (mut messages, mut size, mut next) = (Vec::new(), 0, None);
        for message in found {
            size += message.text.as_deref().map_or(0, crate::text::len);
            if size > SHOWN_CHARS && !messages.is_empty() {
                next = messages.last().map(|last: &Message| last.seq);
                break;
            }
            messages.push(message);
        }
        // A page read forwards says itself whether more follows.
        if after.is_some() && next.is_none() && more {
            next = messages.last().map(|last| last.seq);
        }
        let earlier = match (window.after, after) {
            (Some(_), _) => false,
            (None, Some(after)) => after > 0,
            (None, None) => more,
        };
        self.states(&chat, &mut messages);
        if let Some(last) = messages.last() {
            self.mark_read(&chat.id, last.seq)?;
        }
        Ok(Reading {
            earlier_before: messages.first().filter(|_| earlier).map(|one| one.seq),
            chat,
            messages,
            next_after: next,
            me: self.me.card.clone(),
        })
    }

    /// The one message a notice was about, looked at among those before it.
    pub fn message(&self, chat: &Chat, seq: u64) -> Result<Option<Message>> {
        let window = Window {
            after: None,
            before: Some(seq.saturating_add(1)),
            limit: AROUND,
        };
        let (messages, _) = self.page(chat, &window)?;
        Ok(messages.into_iter().find(|one| one.seq == seq))
    }

    pub fn mark_read(&self, chat: &str, seq: u64) -> Result<()> {
        let mut read = json!({"seq": seq});
        for (key, name) in self.me.told(&self.host.names) {
            read[key] = json!(name);
        }
        self.host
            .post::<Value>(&format!("chats/{chat}/read"), &read)
            .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::{Message, Tags, refuse_repeats};

    fn message(id: &str, from: &str, at: &str) -> Message {
        Message {
            seq: 1,
            id: Some(id.into()),
            at: format!("2026-12-25T{at}:00.000Z"),
            from: Some(from.into()),
            new: true,
            verified: true,
            title: false,
            text: Some("words".into()),
            agent: None,
            card: None,
            project: None,
            human: false,
            reply_to: None,
            answers: None,
            tags: Tags::default(),
            question: None,
            answer: None,
            closes: None,
            state: None,
            pictures: Vec::new(),
            entry: None,
        }
    }

    #[test]
    fn a_message_served_again_or_long_after_a_newer_one_is_refused() {
        let mut messages = [
            message("1", "ada", "18:00"),
            message("2", "ada", "19:00"),
            message("1", "ada", "18:00"),
            // Another machine of the same person, with a slower clock.
            message("3", "ada", "18:45"),
            message("4", "ada", "18:30"),
            // Each person's own time counts.
            message("5", "bo", "10:00"),
            message("6", "bo", "no"),
        ];
        refuse_repeats(&mut messages);
        let kept: Vec<bool> = messages.iter().map(|one| one.verified).collect();
        assert_eq!(kept, [true, true, false, true, false, true, false]);
        assert!(messages[2].text.is_none() && messages[4].text.is_none());
    }
}
