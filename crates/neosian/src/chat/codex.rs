//! A listening Codex session. Setup adds `neosian chat listen codex` to
//! Codex's hooks, as a background hook of a session's start: Codex runs it
//! while it holds the session and ends it itself, about a minute after the
//! session's window was closed. A notice goes into Codex's own queue, which
//! starts a turn in an idle session and waits for a busy one's to end.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::io::{self, BufRead, Read, Seek};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;

use super::closed::Known;
use super::machine;
use super::session::parent;
use super::used::{IDLE, Said, WORKING};
use super::wait::{Notice, Wait, here};

const AGENT: &str = "codex";
/// How Codex marks a session of its terminal window. A helper agent's session
/// has the same mark, and names its parent as the source.
pub const WINDOW: &str = "codex-tui";
const LOOK: Duration = Duration::from_secs(1);
/// The host hears that a session was used at most this often.
const OFTEN: Duration = Duration::from_secs(60);
/// The host waits half a minute to hear that a message arrived.
const PATIENCE: Duration = Duration::from_secs(8);
/// A chat with an unread notice is told of again only after this.
const AGAIN: Duration = Duration::from_secs(600);
const PAYLOAD: u64 = 1 << 20;
/// The most that one look at the record reads.
const READ: u64 = 8 << 20;

/// What Codex says about the session that starts.
#[derive(Deserialize)]
struct Start {
    session_id: String,
    cwd: PathBuf,
    /// Null for a session that is not kept, which takes nothing into a queue.
    transcript_path: Option<PathBuf>,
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

/// The record as it grows. Codex notes in it when a turn begins and ends.
struct Record {
    path: PathBuf,
    at: u64,
}

impl Record {
    fn new(path: PathBuf) -> Self {
        let length = fs::metadata(&path).map_or(0, |about| about.len());
        // A session that goes on has a long one, and only its end matters.
        let at = length.saturating_sub(PAYLOAD);
        Self { path, at }
    }

    /// The lines written since the last look.
    fn more(&mut self) -> Option<String> {
        let mut file = fs::File::open(&self.path).ok()?;
        file.seek(io::SeekFrom::Start(self.at)).ok()?;
        let mut found = Vec::new();
        file.take(READ).read_to_end(&mut found).ok()?;
        let whole = found.iter().rposition(|one| *one == b'\n');
        let end = match whole {
            Some(last) => last + 1,
            // One line longer than a read: it is passed by in parts.
            None if found.len() as u64 == READ => found.len(),
            None => return None,
        };
        self.at += end as u64;
        Some(String::from_utf8_lossy(&found[..end]).into_owned())
    }
}

/// What the last turn noted in these lines says about the session.
fn does(lines: &str) -> Option<&'static str> {
    let turn = |line: &str| {
        if !line.contains("task_") && !line.contains("turn_aborted") {
            return None;
        }
        let line: Value = serde_json::from_str(line).ok()?;
        let event = line
            .get("payload")
            .filter(|_| line["type"] == "event_msg")?;
        match event["type"].as_str()? {
            "task_started" => Some(WORKING),
            "task_complete" | "turn_aborted" => Some(IDLE),
            _ => None,
        }
    };
    lines.lines().rev().find_map(turn)
}

/// Says when the session was used and what it does, and ends when Codex is gone.
fn follow(transcript: PathBuf, codex: u32) -> Receiver<Said> {
    let (tell, told) = channel();
    std::thread::spawn(move || {
        let mut record = Record::new(transcript);
        let mut last: Option<Instant> = None;
        let state = record.more().and_then(|lines| does(&lines));
        if tell.send(Said::Does(state.unwrap_or(IDLE))).is_err() {
            return;
        }
        while parent() == codex {
            std::thread::sleep(LOOK);
            let Some(lines) = record.more() else { continue };
            let state = does(&lines).map(Said::Does);
            let used = last
                .is_none_or(|at| at.elapsed() >= OFTEN)
                .then_some(Said::Used);
            last = used.as_ref().map(|_| Instant::now()).or(last);
            for one in state.into_iter().chain(used) {
                if tell.send(one).is_err() {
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
        notices: false,
        used: Some(follow(transcript, codex)),
        known: Some(Known {
            agent: AGENT.into(),
            native: native.clone(),
            directory: start.cwd,
            model: None,
        }),
        closed: false,
        brief: false,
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
