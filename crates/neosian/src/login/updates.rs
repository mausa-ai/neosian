//! Whether neosian keeps itself up to date here: the person chooses it on the
//! approval page, and the answer is fetched once, after that sign-in. The host
//! has no other say in it: what is installed has to carry neosian's own signature.

use super::host::{self, Discovery};
use crate::update;
use serde::Deserialize;
use std::path::Path;

/// Asked only for an installation that neosian can replace.
pub fn asked(document: &Discovery) -> bool {
    document.updates_endpoint.is_some() && update::possible()
}

#[derive(Deserialize)]
struct Chosen {
    updates: Option<bool>,
}

/// Keeps what was chosen, and answers it. None where the page did not ask.
pub fn settle(agent: &ureq::Agent, home: &Path, endpoint: &str, token: &str) -> Option<bool> {
    let mut response = agent
        .get(endpoint)
        .header("Authorization", format!("Bearer {token}"))
        .call()
        .ok()?;
    host::status(&response, &[200]).ok()?;
    let chosen: Chosen = host::body(&mut response).ok()?;
    match chosen.updates? {
        true => update::choose(home, "auto").ok()?,
        // Who wants to hear nothing of new releases said so here.
        false if update::chosen(home).as_deref() == Some("off") => {}
        false => update::choose(home, "notify").ok()?,
    }
    chosen.updates
}
