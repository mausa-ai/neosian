//! What chats say, from `assets/prompts/chat.yaml`.

use crate::assets::{CHAT, block, quoted, render};

/// A sentence by key; a missing key is a build defect a unit test catches.
pub fn say(key: &str) -> String {
    quoted(CHAT, key).unwrap_or_else(|| panic!("chat.yaml carries {key}"))
}

pub fn fill(key: &str, variables: &[(&str, &str)]) -> String {
    render(&say(key), variables)
}

/// A several-line notice, without its last newline.
pub fn passage(key: &str, variables: &[(&str, &str)]) -> String {
    let text = block(CHAT, key).unwrap_or_else(|| panic!("chat.yaml carries {key}"));
    render(text.trim_end(), variables)
}

/// The answer to a host's refusal, when it has its own words.
pub fn refusal(code: &str) -> Option<String> {
    quoted(CHAT, &format!("code_{code}"))
}

/// What boards say, from `assets/prompts/board.yaml`.
pub mod board {
    use crate::assets::{BOARD, quoted, render};

    pub fn say(key: &str) -> String {
        quoted(BOARD, key).unwrap_or_else(|| panic!("board.yaml carries {key}"))
    }

    pub fn fill(key: &str, variables: &[(&str, &str)]) -> String {
        render(&say(key), variables)
    }
}
