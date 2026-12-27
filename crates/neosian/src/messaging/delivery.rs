//! Bounded context injection (`messaging/delivery.py`, `history.py`,
//! DESIGN §34): the summary line of a message, the inbox frame a hook
//! delivers within its budget, and the annotation a search hit carries.
//! Rendering never marks anything read, including overflow or failure.

use super::mailbox::{LIST_LIMIT, ListStatus, Mailbox};
use super::types::{CONTEXT_CHARS, InboxMessage};
use crate::assets::{MESSAGES, block, quoted, render};
use crate::conversation::Error;
use crate::store::time::Stamp;
use crate::text::{head, len};

pub fn summary(item: &InboxMessage) -> String {
    format!(
        "[{} occurrence={} scope={} from={} at={} status={} actionable={}]\n{}",
        item.id,
        item.occurrence,
        item.scope,
        item.actor,
        item.created_at.utc().iso(),
        item.status,
        if item.actionable { "True" } else { "False" },
        item.body
    )
}

/// The summary, and the latest outcome when one was recorded.
pub fn annotation(item: &InboxMessage) -> String {
    match item
        .outcome
        .as_deref()
        .filter(|outcome| !outcome.is_empty())
    {
        Some(outcome) => format!("{}\nLatest outcome: {outcome}", summary(item)),
        None => summary(item),
    }
}

/// The inbox frame within `CONTEXT_CHARS`: every unread summary that
/// fits, the last one cut to the room left, nothing when there is none.
pub fn context(mailbox: &Mailbox) -> Result<String, Error> {
    if crate::home::home().is_ok_and(|home| super::glance::muted(&home)) {
        return Ok(String::new());
    }
    let items = mailbox.list(None, ListStatus::Unread, LIST_LIMIT, true, false)?;
    if items.is_empty() {
        return Ok(String::new());
    }
    let template = block(MESSAGES, "context").expect("messages.yaml carries the context frame");
    let session = mailbox.session().unwrap_or("unbound");
    let frame = render(&template, &[("session", session), ("items", "")]);
    let room = CONTEXT_CHARS.saturating_sub(len(&frame));
    let mut lines: Vec<String> = Vec::new();
    let mut used = 0;
    for receipt in &items {
        let mut line = summary(&receipt.message);
        if used + len(&line) > room {
            line = head(&line, room.saturating_sub(used).saturating_sub(1)).to_string();
            if !line.is_empty() {
                lines.push(line);
            }
            break;
        }
        used += len(&line) + 1;
        lines.push(line);
    }
    let items = lines.join("\n");
    let text = render(&template, &[("session", session), ("items", &items)]);
    Ok(head(&text, CONTEXT_CHARS).to_string())
}

/// One of a profile session's: who set it and when, since when it is due, how
/// often it was put off, and what was found last.
fn entry(item: &InboxMessage) -> String {
    let minute = |at: Stamp| at.utc().iso()[..16].replace('T', " ");
    let mut head = format!(
        "- [{} occurrence={} scope={}]",
        item.id, item.occurrence, item.scope
    );
    head += &format!(" set {} UTC by {}", minute(item.created_at), item.actor);
    if item.due_at.instant() > item.created_at.instant() {
        head += &format!(", due {} UTC", minute(item.due_at));
    }
    if item.occurrence > 1 {
        head += &format!(", put off {} times", item.occurrence - 1);
    }
    let found = item.outcome.as_deref().filter(|found| !found.is_empty());
    let found = found.map_or(String::new(), |found| format!("\nLast finding: {found}"));
    format!("{head}:\n{}{found}", item.body)
}

/// The most a session is told of at once. The rest is counted, so that a
/// pile of old ones is one notice and not a queue of them.
const FEW: usize = 3;

/// What a profile session is told of `items` within `CONTEXT_CHARS`: the few
/// that became due last, each within its share of the room, and how many more
/// there are.
pub fn frame(items: &[InboxMessage], session: &str) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    let mut newest: Vec<&InboxMessage> = items.iter().collect();
    newest.sort_by_key(|item| std::cmp::Reverse(item.due_at.instant()));
    newest.truncate(FEW);
    let template = block(MESSAGES, "due").expect("messages.yaml carries the due frame");
    let made = |lines: &str| render(&template, &[("session", session), ("items", lines)]);
    let mut more = String::new();
    if items.len() > newest.len() {
        let count = (items.len() - newest.len()).to_string();
        let words = quoted(MESSAGES, "due_more").expect("messages.yaml");
        more = render(&words, &[("count", &count)]);
    }
    let mut room = CONTEXT_CHARS.saturating_sub(len(&made(&more)));
    let mut lines = String::new();
    for (index, item) in newest.iter().enumerate() {
        let line = entry(item);
        // What a short one leaves goes to those after it.
        let share = (room / (newest.len() - index)).saturating_sub(1);
        let line = match len(&line) > share {
            true => format!("{}…", head(&line, share.saturating_sub(1))),
            false => line,
        };
        room = room.saturating_sub(len(&line) + 1);
        lines += &format!("{line}\n");
    }
    Some(made((lines + &more).trim_end()).trim_end().to_string())
}

/// The one message a wake delivers, framed, the body cut to what the
/// budget leaves after the frame.
pub fn wake_text(item: &InboxMessage) -> String {
    let template = block(MESSAGES, "wake").expect("messages.yaml carries the wake frame");
    let occurrence = item.occurrence.to_string();
    let frame = render(
        &template,
        &[
            ("id", item.id.as_str()),
            ("occurrence", occurrence.as_str()),
            ("scope", item.scope.as_str()),
            ("actor", item.actor.as_str()),
        ],
    );
    let room = (CONTEXT_CHARS + len("{{body}}")).saturating_sub(len(&frame));
    let text = render(&frame, &[("body", head(&item.body, room))]);
    head(&text, CONTEXT_CHARS).to_string()
}
