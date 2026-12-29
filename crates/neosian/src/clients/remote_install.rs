//! What lets a person direct an agent's open sessions from their host's page
//! (DESIGN §40.59): a plugin of its own for Claude Code, through Claude's public
//! plugin CLI. It is here only while remote control is on: `neosian remote on`
//! installs it after the person allowed this computer, and `off` takes it out.

use super::{
    cache_install::{commands, install_with},
    context::Context,
    files::{self, Failure},
    runner, targets,
};
use serde_json::{Value, json};
use std::path::PathBuf;

/// The agents that can be directed so far.
pub const CLIENTS: [&str; 1] = ["claude-code"];
const PLUGIN: &str = "neosian-remote@neosian-remote-local";
const BRIDGE: &str = "plugin/bridge.json";
const MARKETPLACE: &str = ".claude-plugin/marketplace.json";
macro_rules! asset {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!(
                env!("NEOSIAN_ASSETS"),
                "/clients/claude-remote/",
                $name
            )),
        )
    };
}
const ASSETS: [(&str, &str); 5] = [
    asset!(".claude-plugin/plugin.json"),
    asset!("hooks/hooks.json"),
    asset!("hooks/register.js"),
    asset!("package.json"),
    asset!("README.md"),
];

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
pub fn owned(context: &Context) -> Vec<PathBuf> {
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
pub fn install(context: &Context) -> Result<(), String> {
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

/// Take it out again. Nothing is said when it is not there.
pub fn remove(context: &Context) -> Result<(), String> {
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
    for path in owned(context).into_iter().skip(1) {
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
pub fn status(context: &Context) -> Value {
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
