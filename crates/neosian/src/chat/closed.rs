//! Waking a closed session: off unless a person runs `neosian chat resume`
//! on the machine and allows it for the contact. The host names the session
//! that last handled the chat; the client's own command resumes it, with the
//! same notice an open session gets, and the client owns everything after.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::words::{fill, say};

const KEPT: Duration = Duration::from_secs(30 * 24 * 3600);
/// Shorter than the host waits to hear that the message arrived.
const PATIENCE: Duration = Duration::from_secs(20);

/// How this machine finds a session again by the ID the host knows it by.
#[derive(Deserialize, Serialize)]
pub struct Known {
    pub agent: String,
    pub native: String,
    pub directory: PathBuf,
    /// The model it started with, as the client said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// The file of one session. The name comes from the host when a session is
/// resumed, so it holds nothing a path could be made of.
fn file(home: &Path, session: &str) -> Option<PathBuf> {
    let plain = |ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_');
    let fits = (1..=128).contains(&session.len()) && session.chars().all(plain);
    fits.then(|| {
        home.join("login/chat-sessions")
            .join(format!("{session}.json"))
    })
}

/// Remember a session that starts or listens, and forget the ones long unused.
/// Without the file a closed session is not resumed, and one that listens is
/// called what its directory's profile says.
pub fn remember(home: &Path, session: &str, known: &Known) {
    let Some(path) = file(home, session) else {
        return;
    };
    let mut text = json!(known);
    if known.model.is_none() {
        // A listener does not know the model, which the start hook has kept.
        let before = find(home, session).filter(|one| one.native == known.native);
        if let Some(model) = before.and_then(|one| one.model) {
            text["model"] = json!(model);
        }
    }
    keep(&path, &text.to_string());
}

/// Write one session's file, forget those beside it that nobody wrote for a
/// month, and say whether it was written.
pub(crate) fn keep(path: &Path, text: &str) -> bool {
    let Some(directory) = path.parent() else {
        return false;
    };
    if crate::store::fileio::private_mkdir(directory).is_err()
        || crate::store::fileio::atomic_write(path, text, true).is_err()
    {
        return false;
    }
    let now = SystemTime::now();
    for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
        let written = entry.metadata().and_then(|meta| meta.modified());
        let age = written.ok().and_then(|at| now.duration_since(at).ok());
        if age.is_some_and(|age| age > KEPT) {
            let _ = fs::remove_file(entry.path());
        }
    }
    true
}

pub fn find(home: &Path, session: &str) -> Option<Known> {
    let text = fs::read_to_string(file(home, session)?).ok()?;
    serde_json::from_str(&text).ok()
}

/// What the client's own session `native` was last called when it started. Its
/// hook knows the profile however that was chosen; a listener does not, and one
/// that went by the native ID itself named nothing.
pub fn named(home: &Path, agent: &str, native: &str) -> Option<String> {
    let files = fs::read_dir(home.join("login/chat-sessions")).ok()?;
    let found = files.flatten().filter_map(|entry| {
        let name = entry.file_name().into_string().ok()?;
        let name = name.strip_suffix(".json").filter(|name| *name != native)?;
        let name = name.to_owned();
        let known = find(home, &name)?;
        let written = entry.metadata().and_then(|meta| meta.modified()).ok()?;
        (known.agent == agent && known.native == native).then_some((written, name))
    });
    found.max().map(|(_, name)| name)
}

/// Continue the session in Claude Code's own background, with `notice` as
/// what it is told. What it may do there is what the person's settings allow.
pub fn resume(known: &Known, notice: &str) -> Result<(), String> {
    if known.agent != "claude-code" {
        return Err(fill("resume_unsupported", &[("agent", &known.agent)]));
    }
    let mut child = Command::new("claude")
        // Whatever the notice begins with, it is a prompt and no option.
        .args(["--bg", "--resume", &known.native, "--", notice])
        .current_dir(&known.directory)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| say("resume_no_client"))?;
    let deadline = Instant::now() + PATIENCE;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(200));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(say("resume_failed"));
            }
        }
    }
}

/// Resume the closed session a message is for. One that cannot be resumed
/// leaves the chat unread for the next session that starts.
pub(super) fn resumed(mut told: Value, resumes: Option<(&str, Known)>) -> Value {
    let notice = told["notice"].as_str().unwrap_or_default();
    let done = match &resumes {
        Some((_, known)) => resume(known, notice),
        None => Err(say("resume_unknown")),
    };
    told["resumed"] = json!(done.is_ok());
    told["session"] = json!(resumes.map(|(session, _)| session));
    if let Err(reason) = done {
        told["reason"] = json!(reason);
    }
    told
}

#[cfg(test)]
mod tests {
    use super::{Known, find, named, remember};

    #[test]
    fn a_session_is_found_by_its_id_and_a_path_is_no_id() {
        let name = format!("neosian-closed-{}", uuid::Uuid::new_v4());
        let home = std::env::temp_dir().join(name);
        let home = home.as_path();
        let known = Known {
            agent: "claude-code".into(),
            native: "native-1".into(),
            directory: "/work".into(),
            model: None,
        };
        remember(home, "w-1_a", &known);
        assert_eq!(find(home, "w-1_a").unwrap().native, "native-1");
        let model = |model: Option<&str>| Known {
            agent: known.agent.clone(),
            native: known.native.clone(),
            directory: known.directory.clone(),
            model: model.map(str::to_owned),
        };
        remember(home, "w-1_a", &model(Some("m-1")));
        remember(home, "w-1_a", &model(None));
        assert_eq!(find(home, "w-1_a").unwrap().model.as_deref(), Some("m-1"));
        assert_eq!(named(home, "claude-code", "native-1").unwrap(), "w-1_a");
        remember(home, "native-1", &known);
        assert_eq!(named(home, "claude-code", "native-1").unwrap(), "w-1_a");
        assert!(named(home, "codex", "native-1").is_none());
        assert!(named(home, "claude-code", "w-1_a").is_none());
        let outside = home.join("login/other.json");
        std::fs::write(outside, serde_json::to_string(&known).unwrap()).unwrap();
        for name in ["../other", "", "a/b", "a.b", &"x".repeat(129)] {
            remember(home, name, &known);
            assert!(find(home, name).is_none(), "{name}");
        }
        std::fs::remove_dir_all(home).unwrap();
    }
}
