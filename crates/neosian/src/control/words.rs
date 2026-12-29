//! What remote control says, from `assets/prompts/remote.yaml`.

use crate::assets::{REMOTE, quoted, render};
use crate::chat::host::Fail;

pub fn say(key: &str) -> String {
    quoted(REMOTE, key).unwrap_or_else(|| panic!("remote.yaml carries {key}"))
}

pub fn fill(key: &str, variables: &[(&str, &str)]) -> String {
    render(&say(key), variables)
}

/// Why something was not done; a refusal of these routes has its own words.
pub fn why(fail: &Fail) -> String {
    quoted(REMOTE, &format!("code_{}", fail.code())).unwrap_or_else(|| fail.text())
}
