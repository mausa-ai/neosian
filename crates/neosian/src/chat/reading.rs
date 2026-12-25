//! Reading a chat: the unread part with a little before it, in answers small
//! enough for an agent, marked as read only as far as it was shown.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::host::Result;
use super::service::{Chat, Chats, Message, StoredMessage};

const PAGE: usize = 100;
/// How far back a reader looks for the first unread message.
const REACH: usize = 1_000;
/// How much of a chat one answer shows, in characters. A message is never cut.
const SHOWN_CHARS: usize = 40_000;
/// Read messages shown ahead of the unread ones, for context.
const BEFORE_UNREAD: usize = 3;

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
}

pub struct Window {
    pub after: Option<u64>,
    pub before: Option<u64>,
    pub limit: usize,
}

impl Chats {
    fn page(&self, id: &str, window: &Window) -> Result<Page> {
        let mut path = format!("chats/{id}/messages?limit={}", window.limit);
        if let Some(after) = window.after {
            path.push_str(&format!("&after={after}"));
        }
        if let Some(before) = window.before {
            path.push_str(&format!("&before={before}"));
        }
        self.host.get(&path)
    }

    /// The stored messages to show: the page asked for, or the unread ones
    /// with a little of what came before them.
    fn wanted(&self, chat: &Chat, window: &Window) -> Result<(Vec<StoredMessage>, bool)> {
        let page = self.page(&chat.id, window)?;
        if window.after.is_some() || window.before.is_some() || chat.unread == 0 {
            return Ok((page.messages, page.more));
        }
        let (mut messages, mut more) = (page.messages, page.more);
        let unread = usize::try_from(chat.unread).unwrap_or(REACH);
        let enough = |messages: &[StoredMessage]| {
            let incoming = messages.iter().filter(|one| self.incoming(chat, one));
            incoming.count() >= unread + BEFORE_UNREAD
        };
        while more && !enough(&messages) && messages.len() < REACH {
            let before = messages.first().map(|one| one.seq);
            let earlier = self.page(
                &chat.id,
                &Window {
                    after: None,
                    before,
                    limit: PAGE,
                },
            )?;
            more = earlier.more;
            messages.splice(0..0, earlier.messages);
        }
        Ok((messages, more))
    }

    /// Whether a message can count as unread: in a chat with a contact, only
    /// what the contact's side wrote.
    fn incoming(&self, chat: &Chat, message: &StoredMessage) -> bool {
        let envelope = &message.envelope;
        envelope["kind"] == "message"
            && (chat.contact.is_none() || envelope["from"] != self.own.account.as_str())
    }

    /// Read a chat and mark what is shown as read. `session` takes the chat
    /// over: the next message in it goes there first.
    pub fn read(&self, id: &str, window: &Window, session: Option<&str>) -> Result<Reading> {
        let chat = self.chat(id)?;
        let (stored, mut earlier) = self.wanted(&chat, window)?;
        let explicit = window.after.is_some() || window.before.is_some();
        let mut unread = usize::try_from(chat.unread).unwrap_or(usize::MAX);
        let mut from = 0;
        let mut news = vec![false; stored.len()];
        if explicit || unread == 0 {
            unread = 0;
        }
        for (at, message) in stored.iter().enumerate().rev() {
            if unread == 0 {
                break;
            }
            if self.incoming(&chat, message) {
                (news[at], from) = (true, at);
                unread -= 1;
            }
        }
        if from > BEFORE_UNREAD {
            from -= BEFORE_UNREAD;
            earlier = true;
        } else {
            from = 0;
        }
        let (mut messages, mut size, mut next) = (Vec::new(), 0, None);
        for (at, one) in stored.iter().enumerate().skip(from) {
            let (mut message, _) = self.opened(&chat.id, chat.contact.as_deref(), one);
            message.new = news[at];
            size += message.text.as_deref().map_or(0, crate::text::len);
            if size > SHOWN_CHARS && !messages.is_empty() {
                next = messages.last().map(|last: &Message| last.seq);
                break;
            }
            messages.push(message);
        }
        // A page read forwards says itself whether more follows.
        if window.after.is_some() && next.is_none() && earlier {
            next = messages.last().map(|last| last.seq);
        }
        let earlier = earlier && window.after.is_none();
        if let Some(last) = messages.last() {
            self.mark_read(&chat.id, last.seq, session)?;
        }
        Ok(Reading {
            earlier_before: messages.first().filter(|_| earlier).map(|one| one.seq),
            chat,
            messages,
            next_after: next,
        })
    }

    /// The one message a notice was about.
    pub fn message(&self, chat: &Chat, seq: u64) -> Result<Option<Message>> {
        let window = Window {
            after: Some(seq.saturating_sub(1)),
            before: None,
            limit: 1,
        };
        let page = self.page(&chat.id, &window)?;
        let found = page.messages.into_iter().find(|one| one.seq == seq);
        Ok(found.map(|one| self.opened(&chat.id, chat.contact.as_deref(), &one).0))
    }

    pub fn mark_read(&self, chat: &str, seq: u64, session: Option<&str>) -> Result<()> {
        let read = json!({"seq": seq, "session": session});
        self.host
            .post::<Value>(&format!("chats/{chat}/read"), &read)
            .map(drop)
    }
}
