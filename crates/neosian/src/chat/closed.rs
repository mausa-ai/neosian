//! Waking a closed session: off unless a person runs `neosian chat resume`
//! on the machine and allows it for the contact. The host names the session
//! that last handled the chat; the client's own command resumes it, with the
//! same notice an open session gets, and the client owns everything after.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};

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

/// Remember a session that listens, and forget the ones long unused. Without
/// the file a closed session is not resumed, and nothing else changes.
pub fn remember(home: &Path, session: &str, known: &Known) {
    let Some(path) = file(home, session) else {
        return;
    };
    let Some(directory) = path.parent() else {
        return;
    };
    if crate::store::fileio::private_mkdir(directory).is_err() {
        return;
    }
    let text = serde_json::to_string(known).expect("plain data");
    let _ = crate::store::fileio::atomic_write(&path, &text, true);
    let now = SystemTime::now();
    for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
        let written = entry.metadata().and_then(|meta| meta.modified());
        let age = written.ok().and_then(|at| now.duration_since(at).ok());
        if age.is_some_and(|age| age > KEPT) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

pub fn find(home: &Path, session: &str) -> Option<Known> {
    let text = fs::read_to_string(file(home, session)?).ok()?;
    serde_json::from_str(&text).ok()
}

/// Continue the session in Claude Code's own background, with `notice` as
/// what it is told. What it may do there is what the person's settings allow.
pub fn resume(known: &Known, notice: &str) -> Result<(), String> {
    if known.agent != "claude-code" {
        return Err(fill("resume_unsupported", &[("agent", &known.agent)]));
    }
    let mut child = Command::new("claude")
        .args(["--bg", "--resume", &known.native, notice])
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

#[cfg(test)]
mod tests {
    use super::{Known, find, remember};

    #[test]
    fn a_session_is_found_by_its_id_and_a_path_is_no_id() {
        let name = format!("neosian-closed-{}", uuid::Uuid::new_v4());
        let home = std::env::temp_dir().join(name);
        let home = home.as_path();
        let known = Known {
            agent: "claude-code".into(),
            native: "native-1".into(),
            directory: "/work".into(),
        };
        remember(home, "w-1_a", &known);
        assert_eq!(find(home, "w-1_a").unwrap().native, "native-1");
        let outside = home.join("login/other.json");
        std::fs::write(outside, serde_json::to_string(&known).unwrap()).unwrap();
        for name in ["../other", "", "a/b", "a.b", &"x".repeat(129)] {
            remember(home, name, &known);
            assert!(find(home, name).is_none(), "{name}");
        }
        std::fs::remove_dir_all(home).unwrap();
    }
}
