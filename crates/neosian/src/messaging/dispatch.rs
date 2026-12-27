//! One mailbox command service shared by the CLI and MCP.

use super::mailbox::{ListStatus, Mailbox, Receipt};
use super::repeat::Repeat;
use super::types::{Action, Audience, Delivery, check_target, due_time, to_value};
use super::writes::{Send, Update};
use crate::conversation::Error;
use crate::memory::dispatch::{Memory, Outcome};
use crate::pyfmt::dumps_spaced;
use crate::repr::repr;
use crate::store::time::{Stamp, Unreadable};
use serde_json::{Map, Value, json};

pub const COMMANDS: [&str; 10] = [
    "send", "list", "view", "ack", "claim", "renew", "release", "complete", "snooze", "cancel",
];
pub const AUDIENCES: [&str; 2] = ["user", "agent"];
pub const DELIVERIES: [&str; 2] = ["next_activity", "wake"];
pub const STATUSES: [&str; 5] = ["unread", "open", "scheduled", "closed", "all"];

fn receipt_json(receipt: &Receipt) -> Map<String, Value> {
    let mut value = Map::new();
    value.insert("version".to_string(), json!(receipt.version));
    value.extend(to_value(&receipt.message));
    value
}

fn dumps(value: &Map<String, Value>) -> String {
    dumps_spaced(&Value::Object(value.clone()), true, false)
}

/// The Python tool's `except (NeosianError, ValueError)`: the sentence.
fn refused(error: Error) -> Outcome {
    match error {
        Error::Value(sentence) => Outcome::fail(sentence),
        Error::Memory(error) => Outcome::fail(error.message),
        Error::Conversation(refused) => Outcome::fail(refused.message),
        Error::Io(error) => Outcome::fail(format!("Tool 'messages' failed: {error}")),
    }
}

/// `datetime.fromisoformat(due_at)`, then `utc()`'s rule.
fn moment(text: Option<&str>) -> Result<Option<Stamp>, Outcome> {
    match text {
        None => Ok(None),
        Some(text) => match Stamp::parse(text) {
            Ok(stamp) => Ok(Some(stamp)),
            Err(Unreadable::Naive) => {
                Err(Outcome::fail("mailbox timestamps must be timezone-aware"))
            }
            Err(Unreadable::Malformed) => Err(Outcome::fail(format!(
                "Invalid isoformat string: {}",
                repr(text)
            ))),
        },
    }
}

/// One command. A write tells this machine's sessions to look again, and a
/// sender whether due reminders are shown here at all.
pub fn dispatch(memory: &Memory, arguments: &Map<String, Value>) -> Outcome {
    let command = text(arguments, "command").unwrap_or_default();
    let mut outcome = perform(memory, arguments, command);
    let home = super::glance::home().filter(|_| !matches!(command, "list" | "view"));
    if let (Some(home), true) = (home, outcome.result.is_ok()) {
        if memory.store.profile().is_some() {
            super::glance::changed(&home);
        }
        if matches!(command, "send" | "snooze") && outcome.reminder.is_none() {
            outcome.reminder = super::glance::silent(&home);
        }
    }
    outcome
}

fn perform(memory: &Memory, arguments: &Map<String, Value>, command: &str) -> Outcome {
    let mailbox = Mailbox::of_mounts(
        memory.store.as_ref(),
        &memory.mounts,
        text(arguments, "session"),
    )
    .with_actor(memory.actor.clone());
    let scope = text(arguments, "scope");
    let selected = scope.map(|scope| {
        memory
            .mounts
            .iter()
            .find(|mount| scope == mount.path || scope == format!("/{}", mount.path))
            .map_or(scope, |mount| mount.scope.as_str())
    });
    let status = ListStatus::parse(text(arguments, "status").unwrap_or("unread"))
        .unwrap_or(ListStatus::Unread);
    let limit = integer(arguments, "limit").unwrap_or(50);
    if command == "list" {
        let limit = usize::try_from(limit).unwrap_or(0);
        return match mailbox.list(selected, status, limit, true, false) {
            Ok(receipts) => {
                let items: Vec<Value> = receipts
                    .iter()
                    .map(|receipt| Value::Object(receipt_json(receipt)))
                    .collect();
                let mut answer = Map::new();
                answer.insert("items".to_string(), Value::Array(items));
                Outcome::ok(dumps(&answer))
            }
            Err(error) => refused(error),
        };
    }
    let Some(selected) = selected else {
        return Outcome::fail("scope is required");
    };
    let due_at = match moment(text(arguments, "due_at")) {
        Ok(due_at) => due_at,
        Err(refusal) => return refusal,
    };
    let delay_seconds = integer(arguments, "delay_seconds");
    if command == "send" {
        let dated = due_at.is_some() || delay_seconds.is_some();
        let (audience, repeat) = match kind(arguments, due_at, dated) {
            Ok(kind) => kind,
            Err(sentence) => return Outcome::fail(sentence),
        };
        let (conversation, turn) = (text(arguments, "conversation"), integer(arguments, "turn"));
        if let Err(sentence) = check_target(selected, conversation, turn) {
            return Outcome::fail(sentence);
        }
        let send = Send {
            context: match super::context::select(memory, arguments) {
                Ok(reference) => reference,
                Err(message) => return Outcome::fail(message),
            },
            scope: selected,
            conversation,
            turn,
            delivery: Delivery::parse(text(arguments, "delivery").unwrap_or("next_activity"))
                .unwrap_or(Delivery::NextActivity),
            actionable: arguments
                .get("actionable")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            due_at,
            delay_seconds,
            about: text(arguments, "about"),
            about_turn: integer(arguments, "about_turn"),
            audience,
            repeat,
        };
        return match mailbox.send(text(arguments, "body").unwrap_or(""), &send) {
            Ok(receipt) => Outcome::ok(dumps(&receipt_json(&receipt))),
            Err(error) => refused(error),
        };
    }
    let Some(message_id) = text(arguments, "message_id") else {
        return Outcome::fail("message_id is required");
    };
    if command == "view" {
        return match mailbox.view(selected, message_id).and_then(|receipt| {
            let history = mailbox.history(selected, message_id)?;
            Ok((receipt, history))
        }) {
            Ok((receipt, history)) => {
                let mut answer = receipt_json(&receipt);
                let versions: Vec<Value> = history
                    .iter()
                    .map(|item| Value::Object(to_value(item)))
                    .collect();
                answer.insert("history".to_string(), Value::Array(versions));
                Outcome::ok(dumps(&answer))
            }
            Err(error) => refused(error),
        };
    }
    let Some(occurrence) = integer(arguments, "occurrence") else {
        return Outcome::fail("occurrence is required; view the message first");
    };
    let action = Action::parse(command).expect("the literal admits an action");
    let update = Update {
        occurrence,
        token: text(arguments, "token"),
        outcome: text(arguments, "outcome"),
        due_at,
        delay_seconds,
    };
    if action == Action::Ack && unheard(&mailbox, selected, message_id) {
        return Outcome::fail(say("unheard"));
    }
    let failed = arguments.get("failed").and_then(Value::as_bool) == Some(true);
    let receipt = match mailbox.update(selected, message_id, action, &update) {
        Ok(receipt) => receipt,
        Err(error) => return refused(error),
    };
    if action == Action::Complete && failed {
        let item = &receipt.message;
        let body = crate::assets::render(
            &say("failed"),
            &[
                ("outcome", update.outcome.unwrap_or_default()),
                ("body", &item.body),
            ],
        );
        let send = Send {
            scope: selected,
            conversation: None,
            turn: None,
            delivery: Delivery::NextActivity,
            actionable: true,
            due_at: Some(mailbox.now()),
            delay_seconds: None,
            about: None,
            about_turn: None,
            context: None,
            audience: Some(Audience::User),
            repeat: None,
        };
        if let Err(error) = mailbox.send(&body, &send) {
            return refused(error);
        }
    }
    Outcome::ok(dumps(&receipt_json(&receipt)))
}

fn say(key: &str) -> String {
    let said = crate::assets::quoted(crate::assets::MESSAGES, key);
    said.unwrap_or_else(|| panic!("messages.yaml carries {key}"))
}

/// The sentence for an agent that sets a due time and does not say for whom: a
/// guess would be silence where the person counts on it. A script's command that
/// was right before 3.6.0 stays right, and its reminder waits for the person.
pub fn unsaid(arguments: &Map<String, Value>) -> Option<String> {
    // A time that is none is refused as such first.
    let dated = matches!(moment(text(arguments, "due_at")), Ok(Some(_)))
        || integer(arguments, "delay_seconds").is_some_and(|delay| delay > 0);
    let sends = text(arguments, "command") == Some("send");
    (sends && dated && text(arguments, "for").is_none()).then(|| say("needs_for"))
}

/// Whom a new message is for, and how it comes back.
fn kind(
    arguments: &Map<String, Value>,
    due_at: Option<Stamp>,
    dated: bool,
) -> Result<(Option<Audience>, Option<Repeat>), String> {
    let audience = text(arguments, "for").and_then(Audience::parse);
    let now = Stamp::now();
    let first = due_time(now, due_at, integer(arguments, "delay_seconds"))?;
    if audience == Some(Audience::User) && text(arguments, "delivery") == Some("wake") {
        return Err(say("user_wakes_none"));
    }
    let (until, timezone) = (text(arguments, "until"), text(arguments, "timezone"));
    let Some(every) = text(arguments, "repeat") else {
        return match until.or(timezone) {
            None => Ok((audience, None)),
            Some(_) => Err("until and timezone belong to repeat".to_string()),
        };
    };
    if !dated {
        return Err("repeat needs due_at or delay_seconds: the first date".to_string());
    }
    Repeat::new(every, first, until, timezone).map(|repeat| (audience, Some(repeat)))
}

/// Whether an acknowledgment would say that the person was told in a turn that
/// they did not start.
fn unheard(mailbox: &Mailbox, scope: &str, id: &str) -> bool {
    let away = mailbox
        .session()
        .zip(super::glance::home())
        .is_some_and(|(session, home)| super::glance::away(&home, session));
    away && mailbox
        .view(scope, id)
        .is_ok_and(|receipt| receipt.message.audience == Some(Audience::User))
}

fn text<'a>(arguments: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    arguments.get(key).and_then(Value::as_str)
}
fn integer(arguments: &Map<String, Value>, key: &str) -> Option<i64> {
    arguments.get(key).and_then(Value::as_i64)
}
