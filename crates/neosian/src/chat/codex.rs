//! A listening Codex session. Setup adds `neosian chat listen codex` to
//! Codex's hooks, as a background hook of a session's start: Codex runs it
//! while it holds the session and ends it itself, about a minute after the
//! session's window was closed. A notice goes into Codex's own queue, which
//! starts a turn in an idle session and waits for a busy one's to end.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::io::{self, BufRead, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant, SystemTime};

use serde::Deserialize;
use serde_json::Value;

use super::closed::Known;
use super::machine;
use super::wait::{Notice, Wait, here};

const AGENT: &str = "codex";
/// How Codex marks a session of its terminal window. A helper agent's session
/// has the same mark, and names its parent as the source.
const WINDOW: &str = "codex-tui";
const LOOK: Duration = Duration::from_secs(1);
/// The host hears that a session was used at most this often.
const OFTEN: Duration = Duration::from_secs(60);
/// The host waits half a minute to hear that a message arrived.
const PATIENCE: Duration = Duration::from_secs(8);
/// A chat with an unread notice is told of again only after this.
const AGAIN: Duration = Duration::from_secs(600);
const PAYLOAD: u64 = 1 << 20;

/// What Codex says about the session that starts.
#[derive(Deserialize)]
struct Start {
    session_id: String,
    cwd: PathBuf,
    /// Null for a session that is not kept, which takes nothing into a queue.
    transcript_path: Option<PathBuf>,
}

/// Whoever started this process; another one once that has ended.
fn parent() -> u32 {
    #[cfg(unix)]
    return std::os::unix::process::parent_id();
    #[cfg(not(unix))]
    0
}

/// Whether a person has this session open in a terminal, as its record's first
/// line says; None while there is none. A one-shot `codex exec` would take a
/// message into its queue and end without having told anyone.
fn in_terminal(transcript: &Path) -> Option<bool> {
    let mut first = String::new();
    let file = fs::File::open(transcript).ok()?;
    let mut file = io::BufReader::new(file.take(PAYLOAD));
    file.read_line(&mut first).ok()?;
    if !first.ends_with('\n') {
        // Still being written, unless it is longer than any that Codex writes.
        return (first.len() as u64 >= PAYLOAD).then_some(false);
    }
    let first: Value = serde_json::from_str(&first).unwrap_or_default();
    let first = &first["payload"];
    Some(first["originator"] == WINDOW && first["source"].is_string())
}

fn written(transcript: &Path) -> Option<SystemTime> {
    fs::metadata(transcript).ok()?.modified().ok()
}

/// Says when the session was used, and ends when Codex is gone.
fn follow(transcript: PathBuf, codex: u32) -> Receiver<()> {
    let (tell, told) = channel();
    std::thread::spawn(move || {
        let mut seen = written(&transcript);
        let mut last: Option<Instant> = None;
        while parent() == codex {
            std::thread::sleep(LOOK);
            let now = written(&transcript);
            if now != seen && last.is_none_or(|at| at.elapsed() >= OFTEN) {
                (seen, last) = (now, Some(Instant::now()));
                if tell.send(()).is_err() {
                    return;
                }
            }
        }
    });
    told
}

/// Codex's own command puts the notice in the session's queue.
fn queue(client: &Path, thread: &str, notice: &str) -> bool {
    let child = Command::new(client)
        .args(["queue", "--thread", thread, "--message", notice])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return false;
    };
    let deadline = Instant::now() + PATIENCE;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

/// Listen for the session the hook's payload names. What this prints would
/// reach the model, so it prints nothing.
pub fn listen(home: &Path) -> io::Result<u8> {
    let codex = parent();
    let mut payload = String::new();
    io::stdin()
        .lock()
        .take(PAYLOAD)
        .read_to_string(&mut payload)?;
    let Ok(start) = serde_json::from_str::<Start>(&payload) else {
        return Ok(0);
    };
    let Some(transcript) = start.transcript_path else {
        return Ok(0);
    };
    // One that cannot be told anything leaves the messages to the others.
    let env = std::env::vars().collect();
    let Some(client) = crate::clients::runner::which(AGENT, &env) else {
        return Ok(0);
    };
    if crate::harness::is_child() || !machine::opened(home) {
        return Ok(0);
    }
    // The record is written with the first message.
    let open = loop {
        match in_terminal(&transcript) {
            Some(open) => break open,
            None if parent() != codex => return Ok(0),
            None => std::thread::sleep(LOOK),
        }
    };
    if !open {
        return Ok(0);
    }
    let native = start.session_id;
    let (session, project) = here(home, (AGENT, &native), &start.cwd, true);
    let told: RefCell<HashMap<String, (u64, Instant)>> = RefCell::default();
    let hand = |notice: &Notice| {
        // One notice is enough while the agent has not read what the last one
        // was about: it is still in the queue, and that read shows this too.
        let waits = |(seq, at): &(u64, Instant)| {
            notice.unread.is_some_and(|first| first <= *seq) && at.elapsed() < AGAIN
        };
        if told.borrow().get(&notice.chat).is_some_and(waits) {
            return true;
        }
        let taken = queue(&client, &native, &notice.text);
        if taken {
            let now = (notice.seq, Instant::now());
            told.borrow_mut().insert(notice.chat.clone(), now);
        }
        taken
    };
    Wait {
        home,
        session: &session,
        agent: AGENT,
        project,
        text: false,
        once: false,
        used: Some(follow(transcript, codex)),
        known: Some(Known {
            agent: AGENT.into(),
            native: native.clone(),
            directory: start.cwd,
        }),
        closed: false,
        timeout: None,
        hand: Some(&hand),
    }
    .run(&mut io::sink())
}

#[cfg(test)]
mod tests {
    use super::in_terminal;
    use crate::testing::Scratch;

    #[test]
    fn only_a_session_opened_in_a_terminal_listens() {
        let scratch = Scratch::new("codex-source");
        let at = scratch.path().join("rollout.jsonl");
        assert_eq!(in_terminal(&at), None);
        for (first, open) in [
            ("", None),
            (r#"{"payload":{"originator":"codex-tui"}}"#, None),
            (
                "{\"payload\":{\"originator\":\"codex-tui\",\"source\":\"vscode\"}}\n{\"type\"",
                Some(true),
            ),
            (
                "{\"payload\":{\"originator\":\"codex_exec\",\"source\":\"exec\"}}\n",
                Some(false),
            ),
            (
                "{\"payload\":{\"originator\":\"codex-tui\",\"source\":{\"subagent\":\"review\"}}}\n",
                Some(false),
            ),
            ("{}\n", Some(false)),
            ("not JSON\n", Some(false)),
        ] {
            scratch.plant("rollout.jsonl", first);
            assert_eq!(in_terminal(&at), open, "{first}");
        }
    }
}
