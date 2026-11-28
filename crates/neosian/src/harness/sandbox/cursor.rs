//! Cursor's state and integrations for one child (X5b), from the installed
//! 2026.09.10-fd3934a (`cursor-config/dist/paths.js`, `src/state/index.ts`,
//! `workspace-paths.js`, the MCP, hook and plugin loaders, the workspace
//! trust module). No signed-in turn has run here, so every path is the
//! source's, none observed in a successful run.
//!
//! - The config root is `CURSOR_CONFIG_DIR`, else `$XDG_CONFIG_HOME/cursor`,
//!   else `~/.cursor`; the data root is `CURSOR_DATA_DIR`, else `~/.cursor`.
//!   Both, and `~/.cursor`, are every child's denied roots.
//! - A chat lives in `<config>/chats/<md5 of the workspace path>/<chat>/`,
//!   with `store.db` in SQLite WAL mode (so `-wal` and `-shm`) and
//!   `meta.json`. A first turn's chat ID is Cursor's, so it may create any
//!   chat directory of this workspace at that depth; `send` names its chat.
//! - The workspace's project directory, `<data>/projects/<slug>`, may be
//!   created, nothing in it: its trust marker, MCP approvals, worker log and
//!   transcripts stay unwritable.
//! - Cursor reads MCP servers from `~/.cursor/mcp.json` (the home directory's,
//!   whatever the config root) and each workspace root's `.cursor/mcp.json`;
//!   hooks from `/Library/Application Support/Cursor/hooks.json`,
//!   `~/.cursor/hooks.json`, team hooks under `~/.cursor/managed`, the
//!   project's `.cursor/hooks.json` and Claude Code's `settings.json` files;
//!   plugins from `~/.cursor/plugins`, `~/.claude/plugins` and the project's
//!   `.cursor/settings.json`. A Cursor child may read none of them (nor the
//!   config root's equivalents), in the workspace and every ancestor, each
//!   also where a link leads: every loader catches a failed read and goes
//!   on without that integration, except the project plugin settings, whose
//!   read error is rethrown.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use md5::{Digest, Md5};

use super::super::text::say;
use super::policy::{Rule, escape, resolve, text};

pub const CONFIG_VAR: &str = "CURSOR_CONFIG_DIR";
pub const DATA_VAR: &str = "CURSOR_DATA_DIR";
const TRUST: &str = ".workspace-trusted";
const CHAT_FILES: &str = "(meta\\.json|store\\.db|store\\.db-wal|store\\.db-shm)";
/// Integration files below a config root, and directories.
const USER_FILES: [&str; 2] = ["mcp.json", "hooks.json"];
const USER_DIRS: [&str; 2] = ["plugins", "managed"];
/// Integration files below each workspace root and ancestor.
const PROJECT_FILES: [&str; 5] = [
    ".cursor/mcp.json",
    ".cursor/hooks.json",
    ".cursor/settings.json",
    ".claude/settings.json",
    ".claude/settings.local.json",
];
const ENTERPRISE_HOOKS: &str = "/Library/Application Support/Cursor/hooks.json";

fn outside(path: &Path) -> String {
    say(
        "sandbox_state",
        &[("agent", "cursor"), ("path", &path.display().to_string())],
    )
}

/// A variable's value when set and not blank, as Cursor reads it.
fn set(var: &dyn Fn(&str) -> Option<OsString>, name: &str) -> Option<PathBuf> {
    var(name)
        .filter(|value| !value.to_string_lossy().trim().is_empty())
        .map(PathBuf::from)
}

/// A root Cursor would use, canonical and strictly below the home
/// directory; a relative value refuses, since Cursor would take it from the
/// child's directory.
fn below(home: &Path, wanted: &Path) -> Result<PathBuf, String> {
    resolve(wanted)
        .filter(|root| root.starts_with(home) && root != home)
        .ok_or_else(|| outside(wanted))
}

pub fn config_root(home: &Path, var: &dyn Fn(&str) -> Option<OsString>) -> Result<PathBuf, String> {
    let wanted = match (set(var, CONFIG_VAR), set(var, "XDG_CONFIG_HOME")) {
        (Some(dir), _) => dir,
        (None, Some(xdg)) => xdg.join("cursor"),
        (None, None) => home.join(".cursor"),
    };
    below(home, &wanted)
}

pub fn data_root(home: &Path, var: &dyn Fn(&str) -> Option<OsString>) -> Result<PathBuf, String> {
    let wanted = set(var, DATA_VAR).unwrap_or_else(|| home.join(".cursor"));
    below(home, &wanted)
}

/// Every place Cursor keeps configuration or data, for every child's
/// denied roots.
pub fn roots(home: &Path, var: &dyn Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let mut found = vec![home.join(".cursor")];
    found.extend(config_root(home, var).ok());
    found.extend(data_root(home, var).ok());
    found
}

/// The workspace's chats directory: the MD5 of its path, in hex.
pub fn chats(config: &Path, directory: &Path) -> PathBuf {
    let digest = Md5::digest(directory.to_string_lossy().as_bytes());
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    config.join("chats").join(hex)
}

/// Cursor's name for a workspace below `projects`: every character but an
/// ASCII letter or digit a dash, runs of dashes one, none at either end.
pub fn slug(directory: &Path) -> String {
    let mut out = String::new();
    for c in directory.to_string_lossy().chars() {
        let c = if c.is_ascii_alphanumeric() { c } else { '-' };
        if !(c == '-' && out.ends_with('-')) {
            out.push(c);
        }
    }
    out.trim_matches('-').to_string()
}

/// The policy's allowances for a Cursor child, and the places it may not
/// read.
pub struct Rules {
    pub allow: Vec<Rule>,
    pub hidden: Vec<String>,
}

pub fn rules(
    home: &Path,
    var: &dyn Fn(&str) -> Option<OsString>,
    directory: &Path,
    chat: Option<&str>,
) -> Result<Rules, String> {
    let config = config_root(home, var)?;
    let data = data_root(home, var)?;
    let chats = chats(&config, directory);
    let shown = text(&chats)?;
    let mut allow = vec![
        Rule::Literal(text(&config.join("chats"))?),
        Rule::Literal(shown.clone()),
        Rule::Literal(text(&data.join("projects").join(slug(directory)))?),
    ];
    let prefix = escape(&shown);
    match chat {
        Some(chat) => {
            allow.push(Rule::Literal(format!("{shown}/{chat}")));
            let chat = escape(chat);
            allow.push(Rule::Pattern(format!("^{prefix}/{chat}/{CHAT_FILES}$")));
        }
        None => {
            allow.push(Rule::Pattern(format!("^{prefix}/[^/]+$")));
            allow.push(Rule::Pattern(format!("^{prefix}/[^/]+/{CHAT_FILES}$")));
        }
    }
    Ok(Rules {
        allow,
        hidden: hidden(home, &config, directory)?,
    })
}

/// Every integration load path, and where an existing one leads.
fn hidden(home: &Path, config: &Path, directory: &Path) -> Result<Vec<String>, String> {
    let user = home.join(".cursor");
    let mut places: Vec<PathBuf> = vec![PathBuf::from(ENTERPRISE_HOOKS)];
    for root in [&user, &config.to_path_buf()] {
        places.extend(
            USER_FILES
                .iter()
                .chain(&USER_DIRS)
                .map(|name| root.join(name)),
        );
    }
    places.push(home.join(".claude/settings.json"));
    places.push(home.join(".claude/plugins"));
    for ancestor in directory.ancestors() {
        places.extend(PROJECT_FILES.iter().map(|name| ancestor.join(name)));
    }
    let mut out = Vec::new();
    for place in places {
        for found in [Some(place.clone()), resolve(&place)].into_iter().flatten() {
            let found = text(&found)?;
            if !out.contains(&found) {
                out.push(found);
            }
        }
    }
    Ok(out)
}

/// Whether Cursor already trusts the workspace, as its trust check reads
/// it: the project directory's marker, or one of an ancestor's other than
/// the home directory, its ancestors and the shortest paths.
pub fn trusted(home: &Path, var: &dyn Fn(&str) -> Option<OsString>, directory: &Path) -> bool {
    let Ok(projects) = data_root(home, var).map(|data| data.join("projects")) else {
        return false;
    };
    let marked = |dir: &Path| projects.join(slug(dir)).join(TRUST).is_file();
    let excluded =
        |dir: &Path| dir == home || home.starts_with(dir) || dir.components().count() < 4;
    marked(directory)
        || directory
            .ancestors()
            .skip(1)
            .any(|dir| !excluded(dir) && marked(dir))
}
