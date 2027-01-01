//! The pictures that a tool gave the agent (`chat/looked.rs` sends them). In the answer of
//! the tool they are long runs of base64, which nobody can look at there and which would
//! fill the history. So they are put aside as files, and the record keeps a word in the
//! place of each. This runs in a hook, which has no time for the network.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use serde_json::Value;

use super::payload::{PROMPT_EVENT, Payload, TOOL_EVENT};
use crate::chat::looked::{About, folder, listed, named};
use crate::chat::picture::{FILE_BYTES, measured};
use crate::conversation::message::falsy;
use crate::profile::filter::{self, BESIDE};
use crate::profile::model::{Capture, Field};
use crate::store::fileio::{remove_file, write_private};
use crate::store::time::Stamp;

pub mod turn;

/// A shorter run is a word, or a picture of a few pixels.
const RUN: usize = 200;
/// How base64 begins of the kinds that are shown: PNG, JPEG, WebP and GIF.
const BEGINS: [&str; 4] = ["iVBORw0KGgo", "/9j/", "UklGR", "R0lGOD"];
/// The longest ID of a step that the host takes.
const CALL: usize = 200;
/// Of one step.
const MOST: usize = 20;
/// Of one conversation. Beyond that the host has not answered for long, and the pictures
/// stay in the record as they came.
const WAITING: usize = 2_000;

/// The pictures that an answer held, and the payload without them.
pub struct Taken {
    pub rest: Payload,
    about: About,
    found: Vec<Vec<u8>>,
}

/// The pictures as files that wait with the open turn. They go again when this is dropped,
/// unless the step is in the record.
pub struct Aside {
    files: Vec<PathBuf>,
    recorded: bool,
}

impl Aside {
    pub fn recorded(mut self) {
        self.recorded = true;
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        for file in self.files.iter().filter(|_| !self.recorded) {
            let _ = remove_file(file);
        }
    }
}

/// None when the payload has no picture, or none that is kept: then the record is what it
/// always was.
pub fn take_out(
    home: &Path,
    agent: &str,
    directory: &Path,
    payload: &Payload,
    policy: &Capture,
) -> Option<Taken> {
    let word = |key: &str| payload.get(key).and_then(Value::as_str);
    let tool = word("tool_name").unwrap_or("tool");
    let kept = policy.fields.contains(&Field::ToolOutputs)
        && !policy.exclude_tools.iter().any(|name| name == tool);
    if word("hook_event_name") != Some(TOOL_EVENT) || !kept {
        return None;
    }
    // A subagent's rounds are not in the record either.
    if payload.get("agent_id").is_some_and(|id| !falsy(id)) {
        return None;
    }
    let mut rest = payload.clone();
    let mut found = Vec::new();
    for key in ["tool_response", BESIDE] {
        if let Some(value) = rest.get_mut(key) {
            // What is never kept is no picture either.
            filter::without_keys(value, policy);
            take(value, &mut found);
        }
    }
    rest.remove(BESIDE);
    if found.is_empty() || !crate::chat::machine::opened(home) {
        return None;
    }
    let at = word("cwd").map_or(directory, Path::new);
    let about = About {
        at: Stamp::now().z(),
        call: word("tool_use_id")
            .filter(|id| (1..=CALL).contains(&id.chars().count()))
            .map(str::to_owned),
        title: named(&title(tool, at, payload, policy)),
        agent: agent.into(),
        project: crate::chat::session::project(at),
        given: false,
    };
    Some(Taken { rest, about, found })
}

/// The pictures among the files that the person gave with this prompt. They belong to the
/// turn that it opens, so they are put aside after that. A file that is gone or no picture
/// is only named, in the words of the prompt.
pub fn keep_given(
    home: &Path,
    agent: &str,
    directory: &Path,
    (id, payload): (&str, &Payload),
    policy: &Capture,
) {
    let word = |key: &str| payload.get(key).and_then(Value::as_str);
    let kept = word("hook_event_name") == Some(PROMPT_EVENT)
        && policy.fields.contains(&Field::Prompt)
        && payload.get("agent_id").is_none_or(falsy);
    let files = word("prompt").filter(|_| kept);
    let files = files.map(|prompt| crate::control::given::of(home, prompt));
    let files = files.unwrap_or_default();
    if files.is_empty() || !crate::chat::machine::opened(home) {
        return;
    }
    let at = word("cwd").map_or(directory, Path::new);
    for file in files {
        let small = file.metadata().is_ok_and(|of| of.len() <= FILE_BYTES);
        let Some(data) = small.then(|| std::fs::read(&file).ok()).flatten() else {
            continue;
        };
        if measured(&data).is_none() {
            continue;
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let about = About {
            at: Stamp::now().z(),
            call: None,
            title: named(&name),
            agent: agent.into(),
            project: crate::chat::session::project(at),
            given: true,
        };
        let taken = Taken {
            rest: Payload::default(),
            about,
            found: vec![data],
        };
        if let Ok(aside) = taken.put_aside(home, id) {
            aside.recorded();
        }
    }
}

impl Taken {
    /// Put them where those of conversation `id` wait, whose turn is open.
    pub fn put_aside(&self, home: &Path, id: &str) -> io::Result<Aside> {
        let folder = folder(home, id);
        let turns = listed(&folder, true);
        let there = turns.iter().map(|turn| listed(&folder.join(turn), false));
        let there = there.chain([listed(&folder, false)]);
        if there.map(|all| all.len()).sum::<usize>() + self.found.len() > WAITING {
            return Err(io::ErrorKind::StorageFull.into());
        }
        let head = serde_json::to_string(&self.about)?;
        let mut aside = Aside {
            files: vec![],
            recorded: false,
        };
        // The order of the names is the order in which they were looked at.
        let now = Stamp::now().instant();
        for (n, picture) in self.found.iter().enumerate() {
            let file = folder.join(format!("{now:020}-{n:02}"));
            aside.files.push(file.clone());
            write_private(&file, |out| {
                writeln!(out, "{head}")?;
                out.write_all(picture)
            })?;
        }
        Ok(aside)
    }
}

/// What the picture is called: the tool, and what it was asked for, as far as the record
/// says that too.
fn title(tool: &str, at: &Path, payload: &Payload, policy: &Capture) -> String {
    let mut input = match policy.fields.contains(&Field::ToolInputs) {
        true => payload.get("tool_input").cloned().unwrap_or_default(),
        false => Value::Null,
    };
    filter::scrub(&mut input, policy);
    let keys = [
        "file_path",
        "path",
        "filePath",
        "url",
        "filename",
        "command",
    ];
    let about = keys.iter().find_map(|key| input[key].as_str());
    let about = about.map(|about| match Path::new(about).strip_prefix(at) {
        Ok(inside) => inside.to_string_lossy().into_owned(),
        Err(_) => about.to_owned(),
    });
    // `mcp__browser__take_screenshot` is a tool of the server `browser`.
    let mut tool = Value::from(tool.rsplit("__").next().unwrap_or(tool));
    filter::scrub(&mut tool, policy);
    let tool = tool.as_str().unwrap_or_default();
    let parts = [
        Some(tool.to_owned()),
        about.filter(|about| !about.is_empty()),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// Take the pictures out of every text in `value`.
fn take(value: &mut Value, found: &mut Vec<Vec<u8>>) {
    match value {
        Value::String(text) => {
            if let Some(rest) = without(text, found) {
                *text = rest;
            }
        }
        Value::Array(all) => all.iter_mut().for_each(|one| take(one, found)),
        Value::Object(all) => all.values_mut().for_each(|one| take(one, found)),
        _ => {}
    }
}

fn is_base64(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=')
}

/// `text` with a word in the place of each picture, or nothing when it has none.
fn without(text: &str, found: &mut Vec<Vec<u8>>) -> Option<String> {
    let bytes = text.as_bytes();
    let (mut rest, mut from, mut at) = (String::new(), 0, 0);
    while at < bytes.len() {
        let run = bytes[at..].iter().take_while(|byte| is_base64(**byte));
        let end = at + run.count();
        if end - at >= RUN && found.len() < MOST {
            // A path or a word can stand right before it.
            let run = &text[at..end];
            let begins = BEGINS
                .iter()
                .find_map(|begins| run.starts_with(begins).then_some(()));
            if let Some((file, (width, height))) = begins.and_then(|()| picture(run)) {
                rest.push_str(&text[from..at]);
                rest.push_str(&format!("[picture, {width} x {height}]"));
                found.push(file);
                from = end;
            }
        }
        at = end.max(at + 1);
    }
    (from > 0).then(|| rest + &text[from..])
}

fn picture(run: &str) -> Option<(Vec<u8>, (u32, u32))> {
    let bare = run.trim_end_matches('=');
    let file = STANDARD_NO_PAD
        .decode(bare)
        .or_else(|_| STANDARD.decode(run));
    let file = file.ok().filter(|file| file.len() as u64 <= FILE_BYTES)?;
    let sides = measured(&file)?;
    Some((file, sides))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, RgbImage};
    use serde_json::json;
    use std::io::Cursor;

    fn drawn(format: ImageFormat) -> Vec<u8> {
        let mut file = Cursor::new(vec![]);
        let picture = RgbImage::from_fn(90, 60, |x, y| {
            image::Rgb([(x * 71) as u8, (y * 53) as u8, (x * y) as u8])
        });
        picture.write_to(&mut file, format).unwrap();
        file.into_inner()
    }

    fn taken(value: &Value) -> (Value, Vec<Vec<u8>>) {
        let (mut value, mut found) = (value.clone(), vec![]);
        take(&mut value, &mut found);
        (value, found)
    }

    #[test]
    fn a_picture_leaves_a_word_wherever_a_client_puts_it() {
        let word = "[picture, 90 x 60]";
        for format in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::Gif] {
            let file = drawn(format);
            let data = STANDARD.encode(&file);
            // As Claude Code reads a file, as a server's tool answers, as an address, and
            // as JSON inside a text.
            let read = json!({"type": "image", "file": {"base64": data, "type": "image/png"}});
            let parts = json!([{"type": "text", "text": "Shot"}, {"type": "image", "data": data}]);
            let address = json!({"url": format!("data:image/png;base64,{data}")});
            let inside = json!(read.to_string());
            for value in [&read, &parts, &address, &inside] {
                let (rest, found) = taken(value);
                assert_eq!(found, std::slice::from_ref(&file));
                let expected = value.to_string().replace(&data, word);
                assert_eq!(rest.to_string(), expected);
            }
        }
    }

    #[test]
    fn what_is_no_picture_stays_as_it_came() {
        let long = "x".repeat(5_000);
        let broken = format!("iVBORw0KGgo{long}");
        for text in [&*long, &broken, "é /9j/ é", "", &"/9j/ ".repeat(900)] {
            let (rest, found) = taken(&json!({"text": text}));
            assert_eq!((rest, found.len()), (json!({"text": text}), 0));
        }
        // More than a step can show stay where they are, and nothing is lost.
        let data = STANDARD.encode(drawn(ImageFormat::Png));
        let (rest, found) = taken(&json!(vec![&data; MOST + 2]));
        assert_eq!(found.len(), MOST);
        assert_eq!(rest[MOST], json!(data));
    }

    fn keeps(fields: Vec<Field>) -> Capture {
        Capture {
            fields,
            remove_keys: vec!["token".into()],
            replacements: vec![crate::profile::model::Replacement {
                from: "hush".into(),
                to: "[gone]".into(),
            }],
            ..Capture::default()
        }
    }

    #[test]
    fn it_is_named_by_the_tool_and_what_it_was_asked() {
        let named = |tool: &str, input: Value, policy: &Capture| {
            let payload = json!({"tool_input": input});
            let payload = payload.as_object().unwrap();
            title(tool, Path::new("/work/shop"), payload, policy)
        };
        let all = keeps(vec![Field::ToolInputs, Field::ToolOutputs]);
        for (tool, input, title) in [
            (
                "Read",
                json!({"file_path": "/work/shop/a/b.png"}),
                "Read · a/b.png",
            ),
            (
                "Read",
                json!({"file_path": "/else/b.png"}),
                "Read · /else/b.png",
            ),
            ("mcp__browser__take_shot", json!({}), "take_shot"),
            // As the record says it: without what the policy replaces and removes.
            (
                "Read",
                json!({"file_path": "/hush/b.png"}),
                "Read · /[gone]/b.png",
            ),
            ("mcp__browser__hush", json!({}), "[gone]"),
        ] {
            assert_eq!(named(tool, input, &all), title);
        }
        let few = keeps(vec![Field::ToolOutputs]);
        assert_eq!(named("Read", json!({"file_path": "/a.png"}), &few), "Read");
    }

    #[test]
    fn they_wait_only_when_their_step_is_in_the_record() {
        let scratch = crate::testing::Scratch::new("looked-aside");
        let taken = Taken {
            rest: Payload::default(),
            about: About::default(),
            found: vec![vec![1], vec![2]],
        };
        let there = || listed(&folder(scratch.path(), "w-1"), false).len();
        let aside = taken.put_aside(scratch.path(), "w-1").unwrap();
        assert_eq!(there(), 2);
        drop(aside);
        assert_eq!(there(), 0);
        taken.put_aside(scratch.path(), "w-1").unwrap().recorded();
        assert_eq!(there(), 2);
        // The folders of closed turns count too.
        let full = Taken {
            found: vec![vec![0]; WAITING - 1],
            ..taken
        };
        assert!(full.put_aside(scratch.path(), "w-1").is_err());
        assert_eq!(there(), 2);
    }

    #[test]
    fn a_file_given_with_another_event_or_without_messages_is_not_kept() {
        let scratch = crate::testing::Scratch::new("given-aside");
        let home = scratch.path();
        let at = home.join("given").join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&at).unwrap();
        let file = at.join("a.png");
        std::fs::write(&file, drawn(ImageFormat::Png)).unwrap();
        let sentence = crate::control::given::prompt("Look", &[]);
        let prompt = format!("{}\n{}", sentence.trim_end(), file.display());
        assert_eq!(crate::control::given::of(home, &prompt), [file]);
        for event in [PROMPT_EVENT, TOOL_EVENT] {
            let payload = json!({"hook_event_name": event, "prompt": prompt});
            let payload = payload.as_object().unwrap().clone();
            // This home has no key for messages, so nothing could ever be sent.
            let policy = keeps(vec![Field::Prompt]);
            keep_given(home, "codex", home, ("w-1", &payload), &policy);
        }
        assert!(listed(&folder(home, "w-1"), false).is_empty());
    }
}
