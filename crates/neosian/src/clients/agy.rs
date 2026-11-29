//! Antigravity CLI (`agy`, measured 1.5.15): its registrations are the
//! `mcpServers` map of `~/.gemini/config/mcp_config.json` or a workspace's
//! `.agents/mcp_config.json` (A1a). No variable relocates that directory;
//! `--at agy=DIR` names it for setup. Antigravity leaves an empty
//! `mcp_config.json` behind, which reads as no servers.

use super::{
    files::{self, FIX, Failure},
    naming::NEW,
    targets::Target,
};
use serde_json::{Value, json};
use std::path::Path;

/// Whether the file exists and holds nothing but whitespace.
pub fn blank(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|text| text.trim().is_empty())
}

/// The document and its exact text; an empty file is an empty document.
pub fn load(path: &Path) -> Result<(Option<String>, Value), Failure> {
    if blank(path) {
        return Ok((std::fs::read_to_string(path).ok(), json!({})));
    }
    files::load_text(path)
}

/// The file's text and the text with our entry set to `entry`.
pub fn with_entry(target: &Target, entry: &Value) -> Result<(Option<String>, String), Failure> {
    let (prior, mut document) = load(&target.path)?;
    if document.get(target.key).is_none() {
        document[target.key] = json!({});
    }
    let Some(servers) = document[target.key].as_object_mut() else {
        return Err(Failure::new(
            format!(
                "{} in {} is not a JSON object; refusing to rewrite it",
                target.key,
                target.path.display()
            ),
            FIX,
        ));
    };
    servers.insert(NEW.into(), entry.clone());
    Ok((prior, files::pretty(&document)))
}

/// The file's text without our entry; `None` when it holds none.
pub fn without(target: &Target) -> Result<Option<String>, Failure> {
    let (_, mut document) = load(&target.path)?;
    let removed = document
        .get_mut(target.key)
        .and_then(Value::as_object_mut)
        .and_then(|servers| servers.shift_remove(NEW));
    Ok(removed.map(|_| files::pretty(&document)))
}
