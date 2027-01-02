//! What the host hears of a reminder for the person, so that it can send the email that one
//! is due: its dates, and nothing that it says (DESIGN §40.60).

use serde_json::{Map, Value};

use super::said::MemoryChange;
use crate::messaging::types::{Audience, PREFIX, decode, message_path, to_value};

/// The reminders that a change speaks of by their ids, as they stand after it. Null is one
/// that is settled or gone.
pub type Heard = Map<String, Value>;

const DATES: [&str; 4] = ["due_at", "read_at", "claim_until", "repeat"];

fn id_in(path: &str) -> Option<&str> {
    let id = path.strip_prefix(PREFIX)?;
    message_path(id).is_ok().then_some(id)
}

/// Nothing of one that the person gets no email about.
fn dates_in(content: &str) -> Option<Value> {
    let message = decode(content).ok()?;
    if message.audience != Some(Audience::User) {
        return None;
    }
    if message.status != "open" {
        return Some(Value::Null);
    }
    let mut all = to_value(&message);
    if message.owner.is_none() {
        all.remove("claim_until");
    }
    let dates = DATES.iter().filter_map(|name| all.remove_entry(*name));
    Some(Value::Object(
        dates.filter(|(_, value)| !value.is_null()).collect(),
    ))
}

pub fn heard(change: &MemoryChange) -> Heard {
    let (gone, made) = match change {
        MemoryChange::Write { path, content, .. } => (None, Some((path, content))),
        MemoryChange::Rename {
            from, to, content, ..
        } => (Some(from), Some((to, content))),
        MemoryChange::Delete { path, .. } | MemoryChange::Erase { path } => (Some(path), None),
    };
    let gone = gone
        .and_then(|path| id_in(path))
        .map(|id| (id, Value::Null));
    let made = made.and_then(|(path, content)| {
        let dates = content.as_deref().map_or(Some(Value::Null), dates_in);
        Some((id_in(path)?, dates?))
    });
    let both = gone.into_iter().chain(made);
    both.map(|(id, dates)| (id.into(), dates)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ID: &str = "26f24ae6-8aa7-4e3d-99e8-9363f9ac08e5";
    const DUE: &str = "2045-01-02T09:00:00Z";

    /// As another neosian or a browser wrote it.
    fn text(more: Value) -> String {
        let mut all = json!({
            "format": 1, "id": ID, "scope": "user:me", "actor": "cli:local", "body": "Call the giraffe",
            "created_at": "2027-01-02T09:00:00Z", "due_at": DUE, "for": "user",
        });
        let Value::Object(more) = more else { panic!() };
        all.as_object_mut().unwrap().extend(more);
        all.to_string()
    }

    fn write(path: &str, content: Option<String>) -> Value {
        Value::Object(heard(&MemoryChange::Write {
            path: path.into(),
            version: 1,
            content,
        }))
    }

    #[test]
    fn the_host_hears_dates_and_no_words() {
        let path = format!("{PREFIX}{ID}");
        let told = |more| write(&path, Some(text(more)));
        assert_eq!(told(json!({})), json!({ID: {"due_at": DUE}}));
        let held = json!({"owner": "codex", "claim_token": "t", "claim_until": DUE});
        let dates = json!({"due_at": DUE, "claim_until": DUE});
        assert_eq!(told(held), json!({ID: dates}));
        for settled in ["done", "stopped"] {
            assert_eq!(told(json!({"status": settled})), json!({ID: null}));
        }
        assert_eq!(told(json!({"for": "agent"})), json!({}));
        assert_eq!(write(&path, None), json!({ID: null}));
        // Other documents are nobody's business, whatever they look like.
        assert_eq!(write("plan", Some(text(json!({})))), json!({}));
        assert_eq!(write("messages/plan", Some(text(json!({})))), json!({}));
        assert_eq!(write(&path, Some("Call the giraffe".into())), json!({}));
    }

    #[test]
    fn one_that_is_gone_is_settled() {
        let (path, id) = (format!("{PREFIX}{ID}"), json!({ID: null}));
        let gone = [
            MemoryChange::Erase { path: path.clone() },
            MemoryChange::Delete {
                path: path.clone(),
                version: 2,
            },
            MemoryChange::Rename {
                from: path,
                to: "plan".into(),
                version: 1,
                content: Some(text(json!({}))),
            },
        ];
        for change in gone {
            assert_eq!(Value::Object(heard(&change)), id);
        }
    }
}
