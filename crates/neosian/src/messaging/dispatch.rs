//! One mailbox command service shared by the CLI and MCP.

use super::listing::Listing;
use super::mailbox::{ListStatus, Mailbox, Receipt};
use super::repeat::Repeat;
use super::standing::Standing;
use super::types::{Action, Audience, Delivery, check_target, due_time, to_value};
use super::waking::Switch;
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

/// Who asks. It is no argument, so that an agent's tool cannot say it is a person.
#[derive(Clone, Copy, Default)]
pub struct Asker {
    /// Someone at their own terminal: every message is theirs to see and to finish.
    pub person: bool,
    /// The answer is a page to read, and no data.
    pub page: bool,
}

/// One command of an agent's tool.
pub fn dispatch(memory: &Memory, arguments: &Map<String, Value>) -> Outcome {
    answer(memory, arguments, Asker::default())
}

/// One command. A write tells this machine's sessions to look again, and a
/// sender whether due reminders are shown here at all.
pub fn answer(memory: &Memory, arguments: &Map<String, Value>, asker: Asker) -> Outcome {
    let command = text(arguments, "command").unwrap_or_default();
    let mut outcome = perform(memory, arguments, command, asker);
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

/// The scope that `target` names: a mount's path, or a scope as it is.
pub fn scope_of<'a>(memory: &'a Memory, target: &'a str) -> &'a str {
    let mut mounts = memory.mounts.iter();
    mounts
        .find(|mount| target == mount.path || target == format!("/{}", mount.path))
        .map_or(target, |mount| mount.scope.as_str())
}

fn perform(
    memory: &Memory,
    arguments: &Map<String, Value>,
    command: &str,
    asker: Asker,
) -> Outcome {
    let mailbox = Mailbox::of_mounts(
        memory.store.as_ref(),
        &memory.mounts,
        text(arguments, "session"),
    );
    let doubt = match command {
        "send" | "snooze" | "complete" => doubt(memory, mailbox.session()),
        _ => None,
    };
    let checked = doubt.is_none() && memory.store.profile().is_some();
    let mailbox = mailbox
        .with_actor(memory.actor.clone())
        .checked(checked)
        .of_person(asker.person);
    let scope = text(arguments, "scope");
    let selected = scope.map(|scope| scope_of(memory, scope));
    let status = ListStatus::parse(text(arguments, "status").unwrap_or("unread"))
        .unwrap_or(ListStatus::Unread);
    let limit = integer(arguments, "limit").unwrap_or(50);
    if command == "list" {
        let limit = usize::try_from(limit).unwrap_or(0);
        let asked = Listing {
            status,
            limit,
            addressed: !(asker.person && asker.page),
            wake_only: false,
            text: text(arguments, "match"),
            page: asker.page,
        };
        return match mailbox.listed(selected, &asked) {
            Ok(found) => {
                let items: Vec<Value> = found
                    .receipts
                    .iter()
                    .map(|receipt| Value::Object(receipt_json(receipt)))
                    .collect();
                let mut answer = Map::new();
                answer.insert("items".to_string(), Value::Array(items));
                answer.insert("total".to_string(), Value::from(found.total));
                if !found.missed.is_empty() {
                    answer.insert("missed".to_string(), Value::from(found.missed));
                }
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
        let delivery = text(arguments, "delivery").and_then(Delivery::parse);
        let delivery = delivery.unwrap_or(Delivery::NextActivity);
        let held = held_back(memory, mailbox.session(), delivery);
        let send = Send {
            context: match super::context::select(memory, arguments) {
                Ok(reference) => reference,
                Err(message) => return Outcome::fail(message),
            },
            scope: selected,
            conversation,
            turn,
            delivery: match held {
                Some(_) => Delivery::NextActivity,
                None => delivery,
            },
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
            Ok(receipt) => {
                let mut outcome = Outcome::ok(dumps(&receipt_json(&receipt)));
                outcome.reminder = held.or_else(|| asleep(memory, delivery));
                outcome
            }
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
    let item = &receipt.message;
    if action == Action::Complete && failed {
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
    let mut outcome = Outcome::ok(dumps(&receipt_json(&receipt)));
    if item.delivery == Delivery::Wake && item.status == "open" {
        outcome.reminder = doubt;
    }
    outcome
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

/// Why a reminder that asks to start a turn is saved without that.
fn held_back(memory: &Memory, session: Option<&str>, delivery: Delivery) -> Option<String> {
    if delivery != Delivery::Wake || memory.store.profile().is_none() {
        return None;
    }
    let home = super::glance::home()?;
    Standing::refusal(&home, session.unwrap_or_default()).map(say)
}

/// Why what this session writes may come from a contact: a reminder that takes it
/// in starts no turn any more.
fn doubt(memory: &Memory, session: Option<&str>) -> Option<String> {
    let home = super::glance::home().filter(|_| memory.store.profile().is_some())?;
    Standing::doubt(&home, session.unwrap_or_default()).map(say)
}

/// The sentence for a sender on a machine where nothing starts a turn.
fn asleep(memory: &Memory, delivery: Delivery) -> Option<String> {
    let home = super::glance::home().filter(|_| memory.store.profile().is_some())?;
    let off = delivery == Delivery::Wake && Switch::of(&home) == Switch::Off;
    off.then(|| say("wake_is_off"))
}

/// Whether an acknowledgment would say that the person was told in a turn that
/// they did not start.
fn unheard(mailbox: &Mailbox, scope: &str, id: &str) -> bool {
    let away = mailbox
        .session()
        .zip(super::glance::home())
        .is_some_and(|(session, home)| Standing::of(&home, session).away);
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
