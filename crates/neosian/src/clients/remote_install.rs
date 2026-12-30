//! What lets a person direct an agent's open sessions from their host's page
//! (DESIGN §40.59): a plugin of its own for Claude Code, through Claude's public
//! plugin CLI, and one for OpenCode and an extension for Pi, which are files. They
//! come with the computer's switch, at a sign-in or with `neosian remote on`, and stay
//! while it is off, because the person can turn it on through them. A sign-out takes
//! them out.

use super::{
    adapter::Adapter,
    cache_install::{commands, install_with},
    context::Context,
    files::{self, Failure},
    runner, targets,
};
use serde_json::{Value, json};
use std::path::PathBuf;

/// The agents that can be directed so far.
pub const CLIENTS: [&str; 3] = ["claude-code", "opencode", "pi"];
const PLUGIN: &str = "neosian-remote@neosian-remote-local";
const BRIDGE: &str = "plugin/bridge.json";
const MARKETPLACE: &str = ".claude-plugin/marketplace.json";
macro_rules! asset {
    ($directory:literal, $name:literal) => {
        asset!($directory, $name, $name)
    };
    ($directory:literal, $file:literal, $name:literal) => {
        (
            $name,
            include_str!(concat!(
                env!("NEOSIAN_ASSETS"),
                "/clients/",
                $directory,
                $file
            )),
        )
    };
}
const ASSETS: [(&str, &str); 5] = [
    asset!("claude-remote/", ".claude-plugin/plugin.json"),
    asset!("claude-remote/", "hooks/hooks.json"),
    asset!("claude-remote/", "hooks/register.js"),
    asset!("claude-remote/", "package.json"),
    asset!("claude-remote/", "README.md"),
];
const OPENCODE: [(&str, &str); 4] = [
    asset!("remote/", "attached.js"),
    asset!("opencode-remote/", "package.json"),
    asset!("opencode-remote/", "server.js"),
    asset!("opencode-remote/", "tui.js"),
];
const PI: [(&str, &str); 2] = [
    asset!("remote/", "attached.js"),
    asset!("", "pi-remote.ts", "index.ts"),
];

fn adapter(client: &str, context: &Context) -> Option<Adapter> {
    let (place, files) = match client {
        "opencode" => ("plugins/neosian-remote", OPENCODE.to_vec()),
        "pi" => ("extensions/neosian-remote", PI.to_vec()),
        _ => return None,
    };
    let place = context.directory(client).join(place);
    Some(Adapter { place, files })
}

/// Where Claude Code's is.
fn directory(context: &Context) -> PathBuf {
    let settings = targets::hooks("claude-code", context, "user").path;
    let beside = settings.parent().expect("settings live in a directory");
    beside.join("neosian-remote")
}

/// Whether neosian is set up in `client`, which is where a person expects this.
pub fn expected(client: &str, context: &Context) -> bool {
    targets::registered(&targets::mcp(client, context, "user")).is_some()
}

/// Every file `install` writes, so a caller can restore them.
pub fn owned(client: &str, context: &Context) -> Vec<PathBuf> {
    if let Some(adapter) = adapter(client, context) {
        return adapter.owned();
    }
    let root = directory(context);
    let mut paths = vec![
        targets::hooks("claude-code", context, "user").path,
        root.join(BRIDGE),
        root.join(MARKETPLACE),
    ];
    paths.extend(ASSETS.map(|(name, _)| root.join("plugin").join(name)));
    paths
}

/// Install it for the user, or bring it up to this release.
pub fn install(client: &str, context: &Context) -> Result<(), String> {
    if let Some(adapter) = adapter(client, context) {
        let written = adapter.write(&context.executable);
        return written.map_err(|error| error.message);
    }
    let root = directory(context);
    let write = || {
        files::evidence(&targets::hooks("claude-code", context, "user"))?;
        for (name, text) in ASSETS {
            files::write_text(&root.join("plugin").join(name), text)?;
        }
        let bridge = json!({"neosian": context.executable});
        files::write(&root.join(BRIDGE), &bridge, false)?;
        let marketplace = json!({"name": "neosian-remote-local", "owner": {"name": "Mausa"},
            "plugins": [{"name": "neosian-remote", "source": "./plugin"}]});
        files::write(&root.join(MARKETPLACE), &marketplace, false)
    };
    write().map_err(|error: Failure| error.message)?;
    install_with(&commands(&root, PLUGIN, "user"), context)
}

/// The same as a part of a setup. One that the person turned off in the client stays off.
pub fn put(client: &str, context: &Context) -> Value {
    let status = status(client, context);
    let off = status["installed"] == true && status["enabled"] == false;
    let done = if off {
        Ok(())
    } else {
        install(client, context)
    };
    json!({"success": done.is_ok(), "applied": done.is_ok(), "disabled": off,
        "error": done.err(), "hint": null})
}

/// Take it out again. Nothing is said when it is not there.
pub fn remove(client: &str, context: &Context) -> Result<(), String> {
    if let Some(adapter) = adapter(client, context) {
        adapter.remove();
        return Ok(());
    }
    let root = directory(context);
    if !root.exists() {
        return Ok(());
    }
    let commands = [
        ["uninstall", PLUGIN, "--scope", "user"].as_slice(),
        ["marketplace", "remove", "neosian-remote-local"].as_slice(),
    ];
    for words in commands {
        let argv: Vec<String> = ["claude", "plugin"]
            .iter()
            .chain(words)
            .map(|&word| word.into())
            .collect();
        match runner::run(&argv, &context.env) {
            Some((true, _)) => {}
            Some((false, why)) => return Err(why),
            None => return Err("Claude CLI is not on PATH".into()),
        }
    }
    // Only what this wrote; a directory that holds anything else stays.
    for path in owned(client, context).into_iter().skip(1) {
        let _ = std::fs::remove_file(path);
    }
    for part in [
        "plugin/.claude-plugin",
        "plugin/hooks",
        "plugin",
        ".claude-plugin",
        "",
    ] {
        let _ = std::fs::remove_dir(root.join(part));
    }
    Ok(())
}

/// Whether it is installed and on, and this release's.
pub fn status(client: &str, context: &Context) -> Value {
    if let Some(adapter) = adapter(client, context) {
        let executable = adapter.executable();
        let current = executable
            .as_ref()
            .is_some_and(|one| adapter.is_current(one));
        return json!({"directory": adapter.place, "installed": executable.is_some(),
            "current": current, "enabled": executable.is_some(), "executable": executable});
    }
    let root = directory(context);
    let settings = targets::hooks("claude-code", context, "user").path;
    let settings = files::read(&settings).unwrap_or(Value::Null);
    let bridge = files::read(&root.join(BRIDGE)).unwrap_or(Value::Null);
    let current = ASSETS.iter().all(|(name, text)| {
        std::fs::read_to_string(root.join("plugin").join(name)).is_ok_and(|found| found == *text)
    });
    json!({"directory": root, "installed": bridge.is_object(), "current": current,
        "enabled": settings["enabledPlugins"][PLUGIN], "executable": bridge["neosian"]})
}
