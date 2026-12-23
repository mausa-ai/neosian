//! Short-handle and unambiguous prefix selection for `neosian record held`.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use super::super::landing::aside::{held, opening};
use super::super::landing::queue::Queue;

/// A held turn as chosen: its tree, conversation, number and opening line.
pub(super) type Target = (PathBuf, String, u64, Option<String>);

/// Short 8-character handle for long conversation IDs (`w-<uuid>-<hash>` ->
/// first 8 chars of `<hash>`, other >24-char IDs -> first 8 chars); `None`
/// when `id` is already short.
pub(crate) fn short_handle(id: &str) -> Option<&str> {
    if id.len() <= 24 {
        return None;
    }
    if let Some((_, suffix)) = id.rsplit_once('-')
        && suffix.len() >= 16
        && suffix.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Some(&suffix[..8]);
    }
    Some(&id[..8])
}

/// Whether `selector` matches `conversation_id` as a prefix, a hash prefix
/// after the final `-` (`w-<uuid>-<hash>`), or an >=6-char suffix.
pub(crate) fn matches_short(conversation_id: &str, selector: &str) -> bool {
    if conversation_id == selector || conversation_id.starts_with(selector) {
        return true;
    }
    if let Some((_, suffix)) = conversation_id.rsplit_once('-')
        && suffix.len() >= 16
        && suffix.bytes().all(|b| b.is_ascii_hexdigit())
        && suffix.starts_with(selector)
    {
        return true;
    }
    selector.len() >= 6 && conversation_id.ends_with(selector)
}

/// Resolve an exact `<conversation id>/<n>` or an unambiguous `<short>/<n>`
/// prefix/hash-prefix across `trees`.
pub(super) fn resolve_one(
    selector: &str,
    n: u64,
    raw: &str,
    trees: &[PathBuf],
) -> io::Result<Vec<Target>> {
    let mut found = Vec::new();
    let file = |tree: &Path, id: &str| Queue::part(&Queue::new(tree).held_dir(id), n, "jsonl");
    for tree in trees.iter().filter(|tree| file(tree, selector).is_file()) {
        found.push((
            tree.clone(),
            selector.to_string(),
            n,
            opening(&file(tree, selector))?,
        ));
    }
    if !found.is_empty() {
        return Ok(found);
    }
    let mut matched_ids = BTreeSet::new();
    for tree in trees {
        for entry in held(tree)? {
            if entry.n == n && matches_short(&entry.id, selector) {
                matched_ids.insert(entry.id.clone());
                let path = file(tree, &entry.id);
                found.push((tree.clone(), entry.id, n, opening(&path)?));
            }
        }
    }
    if matched_ids.len() > 1 {
        let candidates: Vec<String> = matched_ids
            .into_iter()
            .map(|c| format!("{c}/{n}"))
            .collect();
        return Err(io::Error::other(format!(
            "{raw} is ambiguous; matches {} — pass a longer prefix or the full ID",
            candidates.join(", ")
        )));
    }
    Ok(found)
}
