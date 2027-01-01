//! What the program's hooks say, and how it reaches neosian. Each hook runs `neosian remote
//! hook`, which hands over what it was given on a socket that only this user can open, and
//! ends. It changes nothing in the program, whatever happens here.

use std::fs;
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use serde_json::{Value, json};

use super::looks::Kind;
use crate::clients::context::shell_join;

/// What a hook can be given: a tool's whole output is in it.
const MOST: u64 = 32 << 20;
/// How long either end waits for the other.
const WAIT: Duration = Duration::from_secs(5);
/// How long the program waits for a hook, in seconds.
const TIMEOUT: u64 = 10;

const VIBE: [&str; 9] = [
    "session_start",
    "session_end",
    "pre_agent",
    "pre_llm",
    "post_llm",
    "pre_tool",
    "post_tool",
    "post_agent",
    "notification",
];
const AGY: [&str; 4] = ["SessionStart", "PreInvocation", "PostInvocation", "Stop"];
/// Of these agy wants to know for which tools.
const AGY_TOOLS: [&str; 2] = ["PreToolUse", "PostToolUse"];

impl Kind {
    /// What the program's own command is called.
    pub fn name(self) -> &'static str {
        match self {
            Self::Vibe => "vibe",
            Self::Agy => "agy",
        }
    }

    /// Put the hooks into `folder`, which the program is then started with.
    pub fn hooks(self, folder: &Path, socket: &Path) -> io::Result<()> {
        let neosian = std::env::current_exe()?;
        let words = [
            &*neosian.to_string_lossy(),
            "remote",
            "hook",
            self.name(),
            &*socket.to_string_lossy(),
        ];
        let command = shell_join(&words.map(str::to_owned));
        let (place, text) = match self {
            Self::Vibe => {
                let quoted = toml::Value::String(command).to_string();
                let all = VIBE.map(|name| {
                    format!(
                        "[[hooks]]\nname = \"neosian-remote-{name}\"\ntype = \"{name}\"\n\
                         command = {quoted}\ntimeout = {TIMEOUT}\n\n"
                    )
                });
                (".vibe/hooks.toml", all.concat())
            }
            Self::Agy => {
                let one = json!({"type": "command", "command": command, "timeout": TIMEOUT});
                let mut all = json!({});
                for name in AGY {
                    all[name] = json!([one]);
                }
                for name in AGY_TOOLS {
                    all[name] = json!([{"matcher": "*", "hooks": [one]}]);
                }
                let all = json!({ "neosian-remote": all });
                (".agents/hooks.json", all.to_string())
            }
        };
        let place = folder.join(place);
        if let Some(parent) = place.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(place, text)
    }
}

fn read(stream: &UnixStream) -> io::Result<Value> {
    stream.set_read_timeout(Some(WAIT))?;
    let mut text = vec![];
    stream.take(MOST).read_to_end(&mut text)?;
    Ok(serde_json::from_slice(&text)?)
}

/// Listen to the hooks until the program is over. They are heard in their order.
pub fn listen(socket: &Path) -> io::Result<Receiver<Value>> {
    let listener = UnixListener::bind(socket)?;
    let (tell, told) = channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            // The hook ends when this end is closed, and by then it is heard.
            if read(&stream).is_ok_and(|said| tell.send(said).is_err()) {
                return;
            }
        }
    });
    Ok(told)
}

/// What a hook runs. It always succeeds: the program goes on without neosian too.
pub fn hook(program: &str, socket: &Path, out: &mut impl Write) -> io::Result<u8> {
    let hand_over = || -> io::Result<()> {
        let mut said = vec![];
        io::stdin().lock().take(MOST).read_to_end(&mut said)?;
        let mut stream = UnixStream::connect(socket)?;
        stream.set_write_timeout(Some(WAIT))?;
        stream.set_read_timeout(Some(WAIT))?;
        stream.write_all(&said)?;
        stream.shutdown(Shutdown::Write)?;
        io::copy(&mut stream, &mut io::sink()).map(drop)
    };
    let _ = hand_over();
    if program == Kind::Agy.name() {
        // It wants an answer, and this one changes nothing.
        writeln!(out, "{{}}")?;
    }
    Ok(0)
}
