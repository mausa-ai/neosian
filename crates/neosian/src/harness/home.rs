//! A child's private home (X6a, X6b): `neosian-harness-<server>-<kind>-<child>`
//! in the temporary directory, mode 0700, holding the child marker so that a
//! later server sweeps it if this one is killed; made at the child's first
//! turn and removed when the child is forgotten. Vibe's is its `VIBE_HOME`;
//! Muse Code's is its `XDG_CONFIG_HOME`, holding a `muse` directory with the
//! person's settings less their hooks and MCP servers, and their sign-in
//! record when it holds no credential. It is not in neosian's home, which no
//! child may write.

use std::path::{Path, PathBuf};

use super::adapter::Agent;
use super::text::say;

/// The kind of private home an agent's child gets, if any.
pub fn kind(agent: Agent) -> Option<&'static str> {
    match agent {
        Agent::Vibe => Some("vibe"),
        Agent::Muse => Some("muse"),
        _ => None,
    }
}

pub fn home(kind: &str, child: &str) -> PathBuf {
    let name = format!("neosian-harness-{}-{kind}-{child}", std::process::id());
    std::env::temp_dir().join(name)
}

/// The child's private home made new, its canonical path returned; a Muse
/// home is then filled (`muse.rs`), or refused with a sentence.
pub fn make(agent: Agent, child: &str) -> Result<Option<PathBuf>, String> {
    use std::os::unix::fs::DirBuilderExt;
    let Some(kind) = kind(agent) else {
        return Ok(None);
    };
    let failed = |e: std::io::Error| {
        say(
            "spawn_failed",
            &[("agent", agent.name()), ("error", &e.to_string())],
        )
    };
    let dir = home(kind, child);
    forget(kind, child);
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .map_err(failed)?;
    std::fs::write(dir.join(super::MARKER), "").map_err(failed)?;
    if agent == Agent::Muse {
        super::muse::fill(&dir)?;
    }
    dir.canonicalize().map(Some).map_err(failed)
}

/// The home a later turn of the child uses, canonical.
pub fn kept(agent: Agent, child: &str) -> Result<Option<PathBuf>, String> {
    let Some(kind) = kind(agent) else {
        return Ok(None);
    };
    let failed = |e: std::io::Error| {
        say(
            "spawn_failed",
            &[("agent", agent.name()), ("error", &e.to_string())],
        )
    };
    home(kind, child).canonicalize().map(Some).map_err(failed)
}

/// The child's private home removed, when it is one neosian made. Vibe
/// unpacks its plugins into read-only directories (seen live), so each
/// directory is made writable before it is emptied; a link is removed, never
/// followed.
pub fn forget(kind: &str, child: &str) {
    let dir = home(kind, child);
    let ours = dir.symlink_metadata().is_ok_and(|m| m.is_dir());
    if ours && dir.join(super::MARKER).is_file() {
        remove(&dir);
    }
}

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
