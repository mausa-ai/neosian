//! Which earlier sessions a conversation comes from. Claude Code gives an open
//! conversation a new session when it moves it to its background; what its
//! chats have for the old one is then for this one. Its transcript says so near
//! its beginning, but only once the first turn was written.

use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use serde::Deserialize;

use super::closed;
use super::session::placed;

/// How far into a transcript the record is looked for.
const LINES: usize = 64;
const BYTES: u64 = 4 * 1024 * 1024;
/// As many as the host takes.
const MOST: usize = 8;

#[derive(Deserialize)]
struct Record {
    r#type: String,
    #[serde(rename = "sessionId")]
    session: String,
    #[serde(default)]
    sessions: Vec<Earlier>,
}

#[derive(Deserialize)]
struct Earlier {
    #[serde(default)]
    id: String,
    #[serde(default)]
    via: String,
}

/// Claude Code's own IDs of them, the last one first. One that another program
/// started from a session is a conversation of its own.
fn natives(transcript: &Path, native: &str) -> Option<Vec<String>> {
    let file = BufReader::new(File::open(transcript).ok()?.take(BYTES));
    let lines = file.lines().take(LINES).map_while(Result::ok);
    let mut records = lines
        .filter(|line| line.contains("\"derived-from\""))
        .filter_map(|line| serde_json::from_str::<Record>(&line).ok());
    let record = records.find(|one| one.r#type == "derived-from" && one.session == native)?;
    let mut found: Vec<String> = Vec::new();
    for one in record.sessions.into_iter().rev() {
        let fits = one.via == "fork" && one.id != native && super::session::is_name(&one.id);
        if fits && !found.contains(&one.id) && found.len() < MOST {
            found.push(one.id);
        }
    }
    Some(found)
}

/// The same by the names the host knows them by.
pub fn before(home: &Path, known: &closed::Known, transcript: &Path) -> Vec<String> {
    let natives = natives(transcript, &known.native).unwrap_or_default();
    let named = |native: &String| {
        closed::named(home, &known.agent, native)
            .unwrap_or_else(|| placed(&known.agent, native, &known.directory))
    };
    natives.iter().map(named).collect()
}

#[cfg(test)]
mod tests {
    use super::super::closed::{Known, remember};
    use super::before;
    use serde_json::json;

    #[test]
    fn a_moved_session_names_the_ones_it_comes_from() {
        let scratch = crate::testing::Scratch::new("chat-origin");
        let known = |native: &str| Known {
            agent: "claude-code".into(),
            native: native.into(),
            directory: scratch.path().into(),
            model: None,
        };
        remember(scratch.path(), "w-first", &known("first"));
        let earlier =
            |id: &str, via: &str| json!({"type": "claude_code_session", "id": id, "via": via});
        let write = |sessions: Vec<serde_json::Value>| {
            let record =
                json!({"type": "derived-from", "v": 1, "sessionId": "now", "sessions": sessions});
            let text = format!("{}\nnot JSON\n{record}\n", json!({"type": "mode"}));
            let path = scratch.path().join("now.jsonl");
            std::fs::write(&path, text).unwrap();
            path
        };
        let path = write(vec![
            earlier("starter", "subprocess"),
            earlier("first", "fork"),
            earlier("second", "fork"),
            earlier("now", "compact"),
            earlier("../else", "fork"),
        ]);
        let found = before(scratch.path(), &known("now"), &path);
        assert_eq!(found.len(), 2);
        assert_eq!(found[1], "w-first");
        // Somebody else's record says nothing about this session.
        assert!(before(scratch.path(), &known("other"), &path).is_empty());
        let path = write(vec![earlier("starter", "subprocess")]);
        assert!(before(scratch.path(), &known("now"), &path).is_empty());
        let nowhere = scratch.path().join("none.jsonl");
        assert!(before(scratch.path(), &known("now"), &nowhere).is_empty());
    }
}
