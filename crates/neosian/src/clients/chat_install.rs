//! The plugin that tells an open Claude Code session of a chat message
//! (DESIGN §40.58), installed through Claude's public plugin CLI beside the
//! registrations, on a machine whose host offers chats.

use super::{
    cache_install::{REPEAT, commands, install_with},
    context::Context,
    files::{self, Failure},
    targets,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub const PLUGIN: &str = "neosian-chat@neosian-chat-local";
const ASSETS: [(&str, &str); 5] = [
    (
        ".claude-plugin/plugin.json",
        include_str!(concat!(
            env!("NEOSIAN_ASSETS"),
            "/clients/claude-chat/.claude-plugin/plugin.json"
        )),
    ),
    (
        "hooks/hooks.json",
        include_str!(concat!(
            env!("NEOSIAN_ASSETS"),
            "/clients/claude-chat/hooks/hooks.json"
        )),
    ),
    (
        "hooks/register.js",
        include_str!(concat!(
            env!("NEOSIAN_ASSETS"),
            "/clients/claude-chat/hooks/register.js"
        )),
    ),
    (
        "package.json",
        include_str!(concat!(
            env!("NEOSIAN_ASSETS"),
            "/clients/claude-chat/package.json"
        )),
    ),
    (
        "README.md",
        include_str!(concat!(
            env!("NEOSIAN_ASSETS"),
            "/clients/claude-chat/README.md"
        )),
    ),
];
const BRIDGE: &str = "plugin/bridge.json";
const MARKETPLACE: &str = ".claude-plugin/marketplace.json";

fn directory(context: &Context, level: &str) -> PathBuf {
    let settings = targets::hooks("claude-code", context, level).path;
    settings
        .parent()
        .expect("settings live in a directory")
        .join("neosian-chat")
}

pub fn install(context: &Context, level: &str, write: bool) -> Value {
    let target = targets::hooks("claude-code", context, level);
    apply(context, level, write).unwrap_or_else(|error| error.payload(&target))
}

fn apply(context: &Context, level: &str, write: bool) -> Result<Value, Failure> {
    let target = targets::hooks("claude-code", context, level);
    files::evidence(&target)?;
    let document = files::load(&target.path)?;
    let root = directory(context, level);
    let commands = commands(&root, PLUGIN, level);
    let mut report = json!({"success":true,"client":"claude-code","config_path":target.path,
        "directory":root,"plugin":PLUGIN,"written":false,"applied":false,"commands":commands,
        "disabled":false,"note":null});
    // Turned off in Claude Code: that is the person's choice, and it stays.
    if document["enabledPlugins"][PLUGIN] == false {
        report["disabled"] = json!(true);
        report["applied"] = json!(write);
        return Ok(report);
    }
    if !write {
        return Ok(report);
    }
    for (name, text) in ASSETS {
        files::write_text(&root.join("plugin").join(name), text)?;
    }
    let bridge = json!({"neosian": context.executable});
    files::write(&root.join(BRIDGE), &bridge, false)?;
    let marketplace = json!({"name":"neosian-chat-local", "owner":{"name":"Mausa"},
        "plugins":[{"name":"neosian-chat", "source":"./plugin"}]});
    files::write(&root.join(MARKETPLACE), &marketplace, false)?;
    report["written"] = json!(true);
    if let Err(why) = install_with(&commands, context) {
        report["success"] = json!(false);
        report["error"] = json!(why);
        report["hint"] = json!(REPEAT);
        return Ok(report);
    }
    report["applied"] = json!(true);
    Ok(report)
}

/// Turned off for every session at this level, as `/plugin` does, and kept off
/// by later setups, logins and `chat connect`. A copy loaded with `claude
/// --plugin-dir` is another plugin to Claude Code and stays on.
pub fn disable(context: &Context, level: &str, write: bool) -> Value {
    let target = targets::hooks("claude-code", context, level);
    let off = || {
        files::evidence(&target)?;
        let mut document = files::load(&target.path)?;
        let plugins = &mut document["enabledPlugins"];
        if plugins.is_null() {
            *plugins = json!({});
        }
        if !plugins.is_object() {
            return Err(Failure::new("enabledPlugins is not an object", files::FIX));
        }
        plugins[PLUGIN] = json!(false);
        if write {
            files::write(&target.path, &document, false)?;
        }
        Ok(
            json!({"success":true,"client":"claude-code","config_path":target.path,
            "plugin":PLUGIN,"disabled":true,"written":write,"applied":write,"note":null}),
        )
    };
    off().unwrap_or_else(|error| error.payload(&target))
}

/// Write the plugin's files to `root`, for `claude --plugin-dir`. A directory
/// that holds anything else is left alone.
pub fn export(root: &Path) -> Result<(), String> {
    let manifest = files::read(&root.join(".claude-plugin/plugin.json"));
    let ours = manifest.is_some_and(|found| found["name"] == "neosian-chat");
    let empty = std::fs::read_dir(root).map_or(!root.exists(), |mut found| found.next().is_none());
    if !ours && !empty {
        return Err(crate::chat::words::say("plugin_occupied"));
    }
    let mut context = Context::new().map_err(|error| error.to_string())?;
    context.binary(None)?;
    let bridge = json!({"neosian": context.executable});
    let write = || {
        for (name, text) in ASSETS {
            files::write_text(&root.join(name), text)?;
        }
        files::write(&root.join("bridge.json"), &bridge, false)
    };
    write().map_err(|error: Failure| error.message)
}

/// Every file `install` writes at this level, so a caller can restore them.
pub fn owned(context: &Context, level: &str) -> Vec<PathBuf> {
    let root = directory(context, level);
    let mut paths = vec![
        targets::hooks("claude-code", context, level).path,
        root.join(BRIDGE),
        root.join(MARKETPLACE),
    ];
    let assets = ASSETS.iter();
    paths.extend(assets.map(|(name, _)| root.join("plugin").join(name)));
    paths
}

/// Whether the plugin is installed for the user, on, and this release's.
pub fn status(context: &Context) -> Value {
    let settings = targets::hooks("claude-code", context, "user").path;
    let settings = files::read(&settings).unwrap_or(Value::Null);
    let root = directory(context, "user");
    let bridge = files::read(&root.join(BRIDGE)).unwrap_or(Value::Null);
    let current = ASSETS.iter().all(|(name, text)| {
        std::fs::read_to_string(root.join("plugin").join(name)).is_ok_and(|found| found == *text)
    });
    json!({"plugin":PLUGIN,"directory":root,"installed":bridge.is_object(),"current":current,
        "enabled":settings["enabledPlugins"][PLUGIN],"executable":bridge["neosian"]})
}

/// After a person allowed this machine: install it for a Claude Code that
/// neosian is set up in. Answers what failed.
pub fn connect() -> Result<bool, String> {
    let mut context = Context::new().map_err(|error| error.to_string())?;
    context.binary(None)?;
    let target = targets::mcp("claude-code", &context, "user");
    if targets::registered(&target).is_none() {
        return Ok(false);
    }
    let report = install(&context, "user", true);
    if report["success"] == true {
        return Ok(true);
    }
    Err(report["error"].as_str().unwrap_or_default().to_owned())
}
