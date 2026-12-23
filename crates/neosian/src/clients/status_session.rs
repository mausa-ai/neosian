//! Local and cloud/profile last-session lookup for `neosian status` (metadata only, no network).

use crate::profile::files::Endpoint;
use crate::profile::resolve::Resolved;
use crate::record::landing::{aside, gate, state::Destination};
use crate::store::FileStore;
use serde_json::{Value, json};
use std::path::Path;

pub(super) fn local(root: &Path, scope: &str) -> Option<Value> {
    if !root.is_dir() {
        return None;
    }
    let store = FileStore::open(root).ok()?;
    let entries = store.list_documents(scope, "sessions/").ok()?;
    let newest = entries
        .iter()
        .rev()
        .filter(|e| !e.redacted)
        .max_by_key(|e| e.updated_at.instant())?;
    let document = store.read(scope, &newest.path).ok()??;
    let agent = document
        .content
        .lines()
        .filter_map(|s| s.strip_prefix("- agent: "))
        .next_back()
        .unwrap_or("-")
        .trim();
    Some(
        json!({"conversation": newest.path.trim_start_matches("sessions/"), "agent": agent,
        "updated_at": newest.updated_at.z(), "path": newest.path}),
    )
}

/// Last recorded session for an active profile or cloud login: local history
/// FileStore, lander `last-landed.toml`, or newest queued/held turn in
/// `profile-spool/`.
pub(super) fn profile(home: &Path, selected: &Resolved) -> Option<Value> {
    if let Some(history) = &selected.profile.history
        && let Some(Endpoint::File { root }) =
            selected.bindings.get(&history.source).map(|b| &b.endpoint)
        && let Some(found) = local(root, &history.scope)
    {
        return Some(found);
    }
    if let Some(l) = gate::read_last_landed(home) {
        let host_match = selected
            .profile
            .history
            .as_ref()
            .and_then(|h| selected.bindings.get(&h.source))
            .is_some_and(|b| match &b.endpoint {
                Endpoint::Http { url, .. } => {
                    let shown = crate::record::landing::state::public_url(url);
                    shown
                        .split_once("://")
                        .map_or(shown.as_str(), |(_, r)| r)
                        .split('/')
                        .next()
                        == Some(l.host.as_str())
                }
                Endpoint::File { root } => root.display().to_string() == l.host,
                Endpoint::Postgres { schema, .. } => {
                    format!("PostgreSQL (schema {schema})") == l.host
                }
            });
        if l.profile.as_deref() == Some(selected.name.as_str())
            || (l.profile.is_none() && host_match)
        {
            return Some(json!({
                "conversation": l.conversation,
                "agent": l.agent,
                "updated_at": l.updated_at,
                "path": l.path,
            }));
        }
    }
    let spool = home.join("profile-spool");
    let mut best: Option<(String, String, String)> = None;
    for queue in ["pending", "held"] {
        for (_, state) in aside::turns(&spool, queue).unwrap_or_default() {
            if let Some(st) = state
                && matches!(&st.destination, Some(Destination::Profile { name, .. }) if name == &selected.name)
                && best.as_ref().is_none_or(|(at, _, _)| st.closed_at > *at)
            {
                best = Some((st.closed_at, st.agent, st.conversation_id));
            }
        }
    }
    best.map(|(updated_at, agent, conv)| {
        json!({"conversation": conv, "agent": agent, "updated_at": updated_at, "path": format!("sessions/{conv}")})
    })
}
