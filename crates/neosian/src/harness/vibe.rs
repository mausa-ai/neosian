//! Mistral Vibe's headless form (X6a), from 3.1.5's help and live runs
//! (record/investigation-2026-11-29, section 3): `-p` with no text, so the
//! prompt is read from standard input, `--output streaming`, the validated
//! directory as `--workdir`, and the mode as Vibe's own approval policy:
//! `ask` with only `read_file` enabled (a headless "ask" is a denial, never a
//! stall) or `--auto-approve`. A first turn takes the session Vibe
//! announces; `send` passes it back with `--resume`. Every run has a private
//! `VIBE_HOME` that neosian made for the child, so no user hook, MCP server,
//! plugin, trusted folder or `.env` of the person's own Vibe home loads, and
//! `VIBE_ENABLE_MCP=false` besides; the API key still comes from the
//! Keychain by HOME or from the environment. Vibe's self-update is switched
//! off through its own configuration variables.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::adapter::{Mode, Plan, Request, Unplanned};
use super::events::{Event, observed};

/// The tools a read-only child may use: Vibe 3.1.5 has no other read tool
/// (`grep` matches no tool; searching goes through `bash`).
pub const READ_TOOLS: [&str; 1] = ["read_file"];

/// The variables every Vibe child is started with, beside `VIBE_HOME`.
const ENV: [(&str, &str); 3] = [
    ("VIBE_ENABLE_MCP", "false"),
    ("VIBE_ENABLE_AUTO_UPDATE", "false"),
    ("VIBE_ENABLE_UPDATE_CHECKS", "false"),
];

fn shown(path: &Path) -> Result<String, Unplanned> {
    path.to_str().map(str::to_string).ok_or(Unplanned::VibeHome)
}

pub fn plan(request: &Request) -> Result<Plan, Unplanned> {
    let home = request.child_home.ok_or(Unplanned::VibeHome)?;
    let mut argv: Vec<String> = ["vibe", "-p", "--output", "streaming", "--workdir"]
        .map(String::from)
        .to_vec();
    argv.push(shown(request.directory)?);
    match request.mode {
        Mode::ReadOnly => {
            argv.extend(["--approval-policy".to_string(), "ask".to_string()]);
            for tool in READ_TOOLS {
                argv.extend(["--enabled-tools".to_string(), tool.to_string()]);
            }
        }
        Mode::Write => argv.push("--auto-approve".to_string()),
    }
    // A resumed session keeps its own model (Vibe: new sessions only).
    match (request.resume, request.model) {
        (Some(session), _) => argv.extend(["--resume".to_string(), session.to_string()]),
        (None, Some(model)) => argv.extend(["--model".to_string(), model.to_string()]),
        (None, None) => {}
    }
    let mut env = vec![("VIBE_HOME".to_string(), shown(home)?)];
    env.extend(ENV.map(|(k, v)| (k.to_string(), v.to_string())));
    Ok(Plan { argv, env })
}

pub(super) fn text(value: Option<&Value>) -> Option<&str> {
    value.and_then(Value::as_str)
}

/// An entry's text blocks, joined.
pub(super) fn words(entry: &Map<String, Value>) -> String {
    entry
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|block| text(block.get("text")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// One line of Vibe's stream, for the parent's display.
pub fn read(event: &Map<String, Value>) -> Vec<Event> {
    let mut events = Vec::new();
    if let Some(session) = text(event.get("sessionId")) {
        events.push(Event::Session(session.to_string()));
    }
    match text(event.get("type")).unwrap_or_default() {
        "message" if text(event.get("role")) == Some("assistant") => {
            let said = words(event);
            if !said.is_empty() {
                events.push(Event::Text(said));
            }
        }
        "effect" => {
            let detail = event.get("detail");
            let state = event.get("state");
            let name = json!(text(detail.and_then(|d| d.get("toolName"))).unwrap_or_default());
            let status = json!(text(state.and_then(|s| s.get("status"))).unwrap_or_default());
            let mut fields = vec![("name", name), ("status", status)];
            let error = state
                .and_then(|s| s.get("error"))
                .and_then(|e| e.get("message"));
            if let Some(error) = text(error) {
                fields.push(("error", json!(error)));
            }
            events.push(observed("tool", &fields));
        }
        _ => {}
    }
    events
}

/// A Vibe child's private home: `neosian-harness-<server>-vibe-<child>` in
/// the temporary directory, mode 0700, holding the child marker so that a
/// later server sweeps it if this one is killed; made at the child's first
/// turn and removed when the child is forgotten. It is not in neosian's
/// home, which no child may write.
#[cfg(unix)]
pub fn home(child: &str) -> std::path::PathBuf {
    let name = format!("neosian-harness-{}-vibe-{child}", std::process::id());
    std::env::temp_dir().join(name)
}

/// The child's private home made new, its canonical path returned.
#[cfg(unix)]
pub fn make(child: &str) -> std::io::Result<std::path::PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    let dir = home(child);
    forget(child);
    std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
    std::fs::write(dir.join(super::MARKER), "")?;
    dir.canonicalize()
}

/// The child's private home removed, when it is one neosian made. Vibe
/// unpacks its plugins into read-only directories (seen live), so each
/// directory is made writable before it is emptied; a link is removed, never
/// followed.
#[cfg(unix)]
pub fn forget(child: &str) {
    let dir = home(child);
    let ours = dir.symlink_metadata().is_ok_and(|m| m.is_dir());
    if ours && dir.join(super::MARKER).is_file() {
        remove(&dir);
    }
}

#[cfg(unix)]
fn remove(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => remove(&path),
            _ => drop(std::fs::remove_file(&path)),
        }
    }
    let _ = std::fs::remove_dir(dir);
}

#[cfg(test)]
mod tests;
