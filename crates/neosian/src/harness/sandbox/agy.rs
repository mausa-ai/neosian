//! An Antigravity child's state and integrations (X6a), from 1.5.20's live
//! runs (record/investigation-2026-11-29, section 2) and its documentation.
//! agy keeps everything below `~/.gemini` with no relocation; its CLI state
//! is `~/.gemini/antigravity-cli`, one of every child's denied roots.
//!
//! - A turn completes with nothing of that writable; continuing a
//!   conversation needs `conversations/`. A child may create a conversation
//!   file there and write it, but none that existed at launch other than its
//!   own conversation's, each denied by name.
//! - agy loads hooks from `~/.gemini/config/hooks.json` and the workspace's
//!   `.agents/hooks.json`, MCP servers from `~/.gemini/config/mcp_config.json`
//!   and `.agents/mcp_config.json`, and plugins (with their own hooks and
//!   servers) from `~/.gemini/config/plugins` and `.agents/plugins`, with no
//!   switch to skip them. A child may read none of them, in the workspace and
//!   every ancestor, each also where a link leads. Live: with the hook and
//!   MCP files unreadable no hook fired, no server started, and the turn
//!   completed.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::super::text::say;
use super::policy::{Rule, escape, resolve, text};

/// The most conversation files a child's policy names (X6a): agy keeps
/// every workspace's conversations in one directory.
pub const CONVERSATIONS_NAMED: usize = 2048;
const USER: [&str; 3] = ["hooks.json", "mcp_config.json", "plugins"];
const PROJECT: [&str; 3] = [
    ".agents/hooks.json",
    ".agents/mcp_config.json",
    ".agents/plugins",
];

/// agy's CLI state directory, below the canonical home.
pub fn root(home: &Path) -> PathBuf {
    home.join(".gemini/antigravity-cli")
}

/// The policy's allowances for an Antigravity child, the conversations it
/// may never write, and the places it may not read.
pub struct Rules {
    pub allow: Vec<Rule>,
    pub protect: Vec<Rule>,
    pub hidden: Vec<String>,
}

pub fn rules(
    home: &Path,
    _var: &dyn Fn(&str) -> Option<OsString>,
    directory: &Path,
    conversation: Option<&str>,
) -> Result<Rules, String> {
    let dir = root(home).join("conversations");
    let shown = text(&dir)?;
    let allow = vec![
        Rule::Literal(shown.clone()),
        Rule::Pattern(format!("^{}/[^/]+$", escape(&shown))),
    ];
    Ok(Rules {
        allow,
        protect: existing(&dir, conversation)?,
        hidden: hidden(home, directory)?,
    })
}

/// Every conversation file there at launch, by name, but the continued
/// conversation's own; past `CONVERSATIONS_NAMED` the child is refused.
fn existing(dir: &Path, conversation: Option<&str>) -> Result<Vec<Rule>, String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(Vec::new());
    };
    let mut rules = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.file_name();
        let own = conversation.is_some_and(|id| name.to_string_lossy().starts_with(id));
        if own {
            continue;
        }
        if rules.len() == CONVERSATIONS_NAMED {
            let most = CONVERSATIONS_NAMED.to_string();
            let shown = dir.display().to_string();
            return Err(say(
                "agy_conversations_many",
                &[("directory", &shown), ("most", &most)],
            ));
        }
        rules.push(Rule::Subpath(text(&entry.path())?));
    }
    Ok(rules)
}

/// Every hook, MCP and plugin configuration agy loads, and where an
/// existing one leads.
fn hidden(home: &Path, directory: &Path) -> Result<Vec<String>, String> {
    let config = home.join(".gemini/config");
    let mut places: Vec<PathBuf> = USER.iter().map(|name| config.join(name)).collect();
    for ancestor in directory.ancestors() {
        places.extend(PROJECT.iter().map(|name| ancestor.join(name)));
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
