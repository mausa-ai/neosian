//! Notices about chat messages, in the clients that can start a turn with one
//! (DESIGN §40.58): Claude Code through its plugin CLI, and Codex, OpenCode
//! and Pi through files of their own. A chat belongs to the machine and not to
//! a project, so those three have them at the user level alone.

use super::{chat_install, chat_parts, context::Context, targets};
use serde_json::Value;
use std::path::PathBuf;

const CLIENTS: [&str; 4] = ["claude-code", "codex", "opencode", "pi"];

/// Whether notices can be installed for `client` at `level`. A listener in
/// Codex ends with the process that started it, which only Unix tells it.
pub fn takes(client: &str, level: &str) -> bool {
    CLIENTS.contains(&client)
        && (client == "claude-code" || level == "user")
        && (client != "codex" || cfg!(unix))
}

/// Install them, unless the person turned them off.
pub fn install(client: &str, context: &Context, level: &str, write: bool) -> Value {
    match client {
        "claude-code" => chat_install::install(context, level, write),
        _ => chat_parts::install(client, context, write),
    }
}

/// Turn them off, and leave them off in later setups, logins and updates.
pub fn disable(client: &str, context: &Context, level: &str, write: bool) -> Value {
    match client {
        "claude-code" => chat_install::disable(context, level, write),
        _ => chat_parts::disable(client, context, write),
    }
}

/// Forget that they were turned off, before they are installed again.
pub fn enable(client: &str, context: &Context, level: &str) {
    match client {
        "claude-code" => chat_install::enable(context, level),
        _ => chat_parts::enable(client, context),
    }
}

/// Whether they are installed for the user, on, and this release's.
pub fn status(client: &str, context: &Context) -> Value {
    match client {
        "claude-code" => chat_install::status(context),
        _ => chat_parts::status(client, context),
    }
}

/// Every file `install` writes for the user, so a caller can restore them.
pub fn owned(client: &str, context: &Context) -> Vec<PathBuf> {
    match client {
        "claude-code" => chat_install::owned(context, "user"),
        _ => chat_parts::owned(client, context),
    }
}

/// After a person allowed this machine: install them in every client that
/// neosian is set up in. Answers whether Codex asks to review its hook, or
/// what failed.
pub fn connect() -> Result<bool, String> {
    let mut context = Context::new().map_err(|error| error.to_string())?;
    context.binary(None)?;
    let mut review = false;
    let mut failed = vec![];
    for client in CLIENTS {
        let target = targets::mcp(client, &context, "user");
        if !takes(client, "user") || targets::registered(&target).is_none() {
            continue;
        }
        let report = install(client, &context, "user", true);
        if report["success"] != true {
            let why = report["error"].as_str().unwrap_or_default();
            failed.push(format!("{}: {why}", target.label));
        }
        review |= report["trust_hint"].is_string();
    }
    if failed.is_empty() {
        return Ok(review);
    }
    Err(failed.join("; "))
}
