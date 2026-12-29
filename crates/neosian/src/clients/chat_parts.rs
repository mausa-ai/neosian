//! The files that tell Codex, OpenCode and Pi of chat messages: a background
//! hook in Codex, a plugin in OpenCode's window and an extension in Pi. What a
//! person turned off is noted beside the client's own settings.

use super::{
    adapter::Adapter,
    context::{Context, shell_join},
    files::{self, FIX, Failure},
    hooks,
    targets::{self, Target},
};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

const EVENT: &str = "SessionStart";
/// Not after a compaction: the same session goes on, and listens already.
const SOURCES: &str = "startup|resume|clear|fork";
/// Codex ends a hook after ten minutes by default, and this one with its session.
const SECONDS: u64 = 30 * 24 * 3600;
const CHOICE: &str = "neosian-chat.json";

const LISTENER: (&str, &str) = (
    "listener.js",
    include_str!(concat!(env!("NEOSIAN_ASSETS"), "/clients/chat/listener.js")),
);
const OPENCODE: [(&str, &str); 4] = [
    LISTENER,
    (
        "package.json",
        include_str!(concat!(
            env!("NEOSIAN_ASSETS"),
            "/clients/opencode-chat/package.json"
        )),
    ),
    (
        "server.js",
        include_str!(concat!(
            env!("NEOSIAN_ASSETS"),
            "/clients/opencode-chat/server.js"
        )),
    ),
    (
        "tui.js",
        include_str!(concat!(
            env!("NEOSIAN_ASSETS"),
            "/clients/opencode-chat/tui.js"
        )),
    ),
];
const PI: [(&str, &str); 2] = [
    LISTENER,
    (
        "index.ts",
        include_str!(concat!(env!("NEOSIAN_ASSETS"), "/clients/pi-chat.ts")),
    ),
];

fn target(client: &str, context: &Context) -> Target {
    targets::hooks(client, context, "user")
}

/// Where the notices are: Codex's hooks, or a directory of ours.
fn place(client: &str, context: &Context) -> PathBuf {
    match client {
        "codex" => target(client, context).path,
        "opencode" => context.directory(client).join("plugins/neosian-chat"),
        _ => context.directory(client).join("extensions/neosian-chat"),
    }
}

pub(super) fn choice(client: &str, context: &Context) -> PathBuf {
    context.directory(client).join(CHOICE)
}

pub(super) fn off(client: &str, context: &Context) -> bool {
    files::read(&choice(client, context)).is_some_and(|found| found["notices"] == "off")
}

/// The plugin of OpenCode or the extension of Pi.
fn adapter(client: &str, context: &Context) -> Option<Adapter> {
    let files = match client {
        "opencode" => OPENCODE.to_vec(),
        "pi" => PI.to_vec(),
        _ => return None,
    };
    let place = place(client, context);
    Some(Adapter { place, files })
}

/// Codex's hook command, and the executable in one that was written before.
fn command(executable: &str) -> String {
    shell_join(&[
        executable.into(),
        "chat".into(),
        "listen".into(),
        "codex".into(),
    ])
}

fn runs(command: &str) -> Option<String> {
    let argv = shlex::split(command)?;
    match argv.as_slice() {
        [executable, verb @ ..] if verb == ["chat", "listen", "codex"] => Some(executable.clone()),
        _ => None,
    }
}

fn group(executable: &str) -> Value {
    json!({"matcher": SOURCES, "hooks": [{"type": "command", "command": command(executable),
        "async": true, "timeout": SECONDS}]})
}

/// Whether the hook for `executable` is there, once and as this release has it.
fn listens(document: &Value, executable: &str) -> bool {
    let groups = document["hooks"][EVENT].as_array().into_iter().flatten();
    let ours = groups.filter(|group| {
        let mut commands = hooks::commands(group).into_iter();
        commands.any(|command| runs(command).is_some())
    });
    ours.eq([&group(executable)])
}

/// Codex's hooks without ours, and with the one for `executable`. A group the
/// person made around ours keeps the rest of it.
fn hooked(mut document: Value, executable: Option<&str>) -> Result<Value, Failure> {
    let broken = || Failure::new(format!("hooks.{EVENT} is not a list of hooks"), FIX);
    if document["hooks"].is_null() {
        document["hooks"] = json!({});
    }
    let events = document["hooks"].as_object_mut().ok_or_else(broken)?;
    let groups = events.entry(EVENT).or_insert_with(|| json!([]));
    let groups = groups.as_array_mut().ok_or_else(broken)?;
    let place = hooks::take(groups, |command| runs(command).is_some());
    groups.splice(place..place, executable.map(group));
    if groups.is_empty() {
        events.remove(EVENT);
    }
    Ok(document)
}

pub fn install(client: &str, context: &Context, write: bool) -> Value {
    let target = target(client, context);
    put(client, context, write).unwrap_or_else(|error| error.payload(&target))
}

fn put(client: &str, context: &Context, write: bool) -> Result<Value, Failure> {
    let target = target(client, context);
    files::evidence(&target)?;
    let place = place(client, context);
    let mut report = json!({"success":true,"client":client,"config_path":place,"written":false,
        "applied":false,"disabled":false,"note":null,"trust_hint":null});
    if off(client, context) {
        report["disabled"] = json!(true);
        report["applied"] = json!(write);
        return Ok(report);
    }
    let mut document = None;
    if client == "codex" {
        let found = files::load(&place)?;
        if !listens(&found, &context.executable) {
            // Codex runs a hook only after a person looked at it.
            report["trust_hint"] = json!(target.trust);
            document = Some(hooked(found, Some(&context.executable))?);
        }
    }
    if !write {
        return Ok(report);
    }
    if let Some(document) = document {
        files::write(&place, &document, false)?;
    }
    if let Some(adapter) = adapter(client, context) {
        adapter.write(&context.executable)?;
    }
    report["written"] = json!(true);
    report["applied"] = json!(true);
    Ok(report)
}

pub fn disable(client: &str, context: &Context, write: bool) -> Value {
    let target = target(client, context);
    let off = || {
        files::evidence(&target)?;
        let place = place(client, context);
        let document = match client {
            "codex" if place.exists() => Some(hooked(files::load(&place)?, None)?),
            _ => None,
        };
        if write {
            files::write(&choice(client, context), &json!({"notices": "off"}), false)?;
            if let Some(document) = document {
                files::write(&place, &document, false)?;
            }
            if let Some(adapter) = adapter(client, context) {
                adapter.remove();
            }
        }
        Ok(
            json!({"success":true,"client":client,"config_path":place,"disabled":true,
            "written":write,"applied":write,"note":null}),
        )
    };
    off().unwrap_or_else(|error: Failure| error.payload(&target))
}

pub fn enable(client: &str, context: &Context) {
    let _ = fs::remove_file(choice(client, context));
}

pub fn owned(client: &str, context: &Context) -> Vec<PathBuf> {
    match adapter(client, context) {
        Some(adapter) => adapter.owned(),
        None => vec![place(client, context)],
    }
}

/// The executable the installed notices start, when they are installed.
fn executable(client: &str, context: &Context) -> Option<String> {
    if let Some(adapter) = adapter(client, context) {
        return adapter.executable();
    }
    let document = files::read(&place(client, context))?;
    let groups = document["hooks"][EVENT].as_array()?.iter();
    groups.flat_map(hooks::commands).find_map(runs)
}

pub fn status(client: &str, context: &Context) -> Value {
    let place = place(client, context);
    let executable = executable(client, context);
    let current = executable.as_ref().is_some_and(|executable| {
        if let Some(adapter) = adapter(client, context) {
            return adapter.is_current(executable);
        }
        files::read(&place).is_some_and(|found| listens(&found, executable))
    });
    let off = off(client, context);
    json!({"directory":place,"installed":executable.is_some(),"current":current,
        "enabled":executable.is_some() && !off,"disabled":off,"executable":executable})
}

#[cfg(test)]
mod tests {
    use super::{group, hooked, listens};
    use serde_json::json;

    #[test]
    fn codex_keeps_every_other_hook() {
        let record = json!({"hooks": [{"type": "command", "command": "neosian record"}]});
        let mine = json!({"type": "command", "command": "say hello"});
        let shared = json!({"matcher": "startup", "hooks": [mine,
            {"type": "command", "command": "'/old path/neosian' chat listen codex"}]});
        let before = json!({"hooks": {"SessionStart": [record, shared], "Stop": [record]}});
        let after = hooked(before, Some("/bin/neosian")).ok().unwrap();
        let rest = json!({"matcher": "startup", "hooks": [mine]});
        assert_eq!(
            after,
            json!({"hooks": {"SessionStart": [record, rest, group("/bin/neosian")],
                "Stop": [record]}})
        );
        assert!(listens(&after, "/bin/neosian") && !listens(&after, "/old path/neosian"));
        let again = hooked(after.clone(), Some("/bin/neosian")).ok().unwrap();
        assert_eq!(again, after);
        // What a person approved in Codex stays approved in its place.
        let moved = json!({"hooks": {"SessionStart": [group("/old/neosian"), record]}});
        let after = hooked(moved, Some("/bin/neosian")).ok().unwrap();
        assert_eq!(
            after["hooks"]["SessionStart"],
            json!([group("/bin/neosian"), record])
        );
        let without = hooked(json!({"hooks": {"SessionStart": [group("neosian")]}}), None);
        assert_eq!(without.ok().unwrap(), json!({"hooks": {}}));
        assert!(hooked(json!({"hooks": {"SessionStart": {}}}), None).is_err());
    }
}
