//! What login says: its sentences, and a host's text as it may be shown. How a line
//! looks is `look`'s, which login shares with the other commands.
use super::terminal::clean;
use crate::assets::{quoted, render};
use std::io;

pub use crate::look::{Mark, Style, View};

const WORDS: &str = include_str!(concat!(env!("NEOSIAN_ASSETS"), "/prompts/login.yaml"));
/// Host text in one line (a name, an address, an account) is cut here.
pub const NAME: usize = 320;

/// A sentence by key; a missing key is a build defect a unit test catches.
pub fn say(key: &str) -> String {
    quoted(WORDS, key).unwrap_or_else(|| panic!("login.yaml carries {key}"))
}

/// A sentence with its `{{name}}` placeholders filled.
pub fn fill(key: &str, variables: &[(&str, &str)]) -> String {
    render(&say(key), variables)
}

/// A display failure, as a login error.
pub fn lost(_: io::Error) -> String {
    "cannot display login progress".into()
}

/// One line of host text, cleaned and bounded.
pub fn host(text: &str) -> String {
    clean(text, NAME, false)
}

#[cfg(test)]
mod tests;
