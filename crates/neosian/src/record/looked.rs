//! The pictures that a tool gave the agent (`chat/looked.rs` sends them). In the answer of
//! the tool they are long runs of base64, which nobody can look at there and which would
//! fill the history. So they are put aside as files, and the record keeps a word in the
//! place of each. This runs in a hook, which has no time for the network.

use std::io::{self, Write};
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use serde_json::Value;

use super::payload::{Payload, TOOL_EVENT};
use crate::chat::looked::{About, folder};
use crate::chat::picture::{FILE_BYTES, measured};
use crate::conversation::message::falsy;
use crate::profile::filter::BESIDE;
use crate::profile::model::{Capture, Field};
use crate::store::fileio::write_private;
use crate::store::time::Stamp;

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

/// The payload without its pictures, once each is a file that waits for conversation `id`.
/// None when it has none, or when they cannot be put aside: then the record keeps them.
pub fn put_aside(
    home: &Path,
    (id, agent): (&str, &str),
    directory: &Path,
    payload: &Payload,
    policy: &Capture,
) -> Option<Payload> {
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
        title: title(tool, at, payload),
        agent: agent.into(),
        project: crate::chat::session::project(at),
    };
    write(&folder(home, id), &about, &found).ok().map(|()| rest)
}

fn write(folder: &Path, about: &About, files: &[Vec<u8>]) -> io::Result<()> {
    let there = std::fs::read_dir(folder).map_or(0, Iterator::count);
    if there + files.len() > WAITING {
        return Err(io::ErrorKind::StorageFull.into());
    }
    let head = serde_json::to_string(about)?;
    // The order of the names is the order in which they were looked at.
    let now = Stamp::now().instant();
    for (n, file) in files.iter().enumerate() {
        write_private(&folder.join(format!("{now:020}-{n:02}")), |out| {
            writeln!(out, "{head}")?;
            out.write_all(file)
        })?;
    }
    Ok(())
}

/// What the picture is called: the tool, and what it was asked for.
fn title(tool: &str, at: &Path, payload: &Payload) -> String {
    let input = payload.get("tool_input").unwrap_or(&Value::Null);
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
    let tool = tool.rsplit("__").next().unwrap_or(tool);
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

    #[test]
    fn it_is_named_by_the_tool_and_what_it_was_asked() {
        let of = |tool: &str, input: Value| {
            let payload = json!({"tool_input": input});
            title(tool, Path::new("/work/shop"), payload.as_object().unwrap())
        };
        assert_eq!(
            of("Read", json!({"file_path": "/work/shop/a/b.png"})),
            "Read · a/b.png"
        );
        assert_eq!(
            of("Read", json!({"file_path": "/else/b.png"})),
            "Read · /else/b.png"
        );
        assert_eq!(of("mcp__browser__take_shot", json!({})), "take_shot");
    }
}
