//! Which sessions of this machine were shown a reminder. After three that did
//! nothing with it, sessions here only count it: the list keeps it.

use std::collections::BTreeMap;
use std::path::Path;

use super::types::InboxMessage;
use crate::store::fileio::{atomic_write, private_mkdir};

/// The most a session is told of at once. The rest is counted, so that a
/// pile of old ones is one notice and not a queue of them.
const FEW: usize = 3;
/// The sessions after which one is no longer shown.
const ENOUGH: usize = 3;
/// How many reminders are remembered, those shown last.
const KEPT: usize = 500;

fn key(item: &InboxMessage) -> String {
    format!("{}#{}", item.id, item.occurrence)
}

/// Of `items`, the few that became due last and are worth showing to `session`,
/// and how many more there are. A session without an ID leaves no trace.
pub fn pick<'a>(
    home: &Path,
    items: &'a [InboxMessage],
    session: Option<&str>,
) -> (Vec<&'a InboxMessage>, usize) {
    let path = home.join("reminders").join("shown.json");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut shown: Vec<(String, Vec<String>)> = serde_json::from_str(&text).unwrap_or_default();
    let by: BTreeMap<&str, &Vec<String>> =
        shown.iter().map(|(key, by)| (key.as_str(), by)).collect();
    let me = session.map(|session| crate::clients::receipt::sha256(session.as_bytes()));
    let mut picked: Vec<&InboxMessage> = items
        .iter()
        .filter(|item| {
            by.get(key(item).as_str())
                .is_none_or(|by| by.len() < ENOUGH || me.as_ref().is_some_and(|me| by.contains(me)))
        })
        .collect();
    picked.sort_by_key(|item| std::cmp::Reverse(item.due_at.instant()));
    picked.truncate(FEW);
    if let Some(me) = me {
        for item in &picked {
            let key = key(item);
            let before = shown.iter().position(|(known, _)| *known == key);
            let mut by = before.map_or(vec![], |at| shown.remove(at).1);
            if !by.contains(&me) {
                by.push(me.clone());
            }
            shown.push((key, by));
        }
        let from = shown.len().saturating_sub(KEPT);
        let text = serde_json::to_string(&shown[from..]).expect("plain data");
        if !picked.is_empty() && private_mkdir(&home.join("reminders")).is_ok() {
            let _ = atomic_write(&path, &text, true);
        }
    }
    let more = items.len() - picked.len();
    (picked, more)
}
