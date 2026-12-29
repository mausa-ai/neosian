//! `neosian remote codex` and `neosian remote muse`: the agent's own terminal,
//! started so that its person can direct it from their page too. An open Codex
//! or Muse Code lets nobody in otherwise. The terminal is theirs as always, and
//! goes on when the page or the connection is gone; with it everything ends.

use std::ffi::OsString;
use std::fs::{self, DirBuilder, File};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tokio::signal::unix::{SignalKind, signal};

use super::codex::{Side, Unix};
use super::session::Session;
use super::words::fill;
use crate::chat::{codex, crypto::random};
use crate::harness::tree::{self, SIGTERM};

/// How long Codex's server may take to listen.
const LISTENS: Duration = Duration::from_secs(20);
const LOOK: Duration = Duration::from_millis(50);
/// How long a program may take to end when it is asked to.
const ENDS: Duration = Duration::from_secs(3);

/// Why it did not start, in words for the person.
type Started = Result<u8, String>;

/// A directory that only this user can read, gone with this value.
struct Private(PathBuf);

impl Private {
    fn new() -> io::Result<Self> {
        let name = format!("neosian-remote-{}", super::kept::hex(&random::<6>()));
        let path = std::env::temp_dir().join(name);
        DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A program that ends with this value.
struct Beside(Child);

impl Drop for Beside {
    fn drop(&mut self) {
        if let Ok(pid) = i32::try_from(self.0.id()) {
            tree::signal(pid, SIGTERM);
        }
        let until = Instant::now() + ENDS;
        while Instant::now() < until {
            if !matches!(self.0.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(LOOK);
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn codex(home: &Path, program: &Path, args: &[OsString]) -> Started {
    let failed = |why: &str| fill("start_failed", &[("agent", "Codex"), ("why", why)]);
    let not = |error: io::Error| failed(&error.to_string());
    let place = Private::new().map_err(not)?;
    let (socket, log) = (place.0.join("s"), place.0.join("log"));
    let address = format!("unix://{}", socket.display());
    let server = Command::new(program)
        .args(["app-server", "--listen", &address])
        // Its sessions are the terminal's, whichever of the two says hello first.
        .env("CODEX_INTERNAL_ORIGINATOR_OVERRIDE", codex::WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(File::create(&log).map_err(not)?)
        .spawn();
    let mut server = Beside(server.map_err(not)?);
    let until = Instant::now() + LISTENS;
    let stream = loop {
        if let Ok(stream) = UnixStream::connect(&socket) {
            break stream;
        }
        let gone = !matches!(server.0.try_wait(), Ok(None));
        if gone || Instant::now() > until {
            let said = fs::read_to_string(&log).unwrap_or_default();
            let last = said.lines().rev().find(|line| !line.trim().is_empty());
            return Err(failed(last.unwrap_or("its server does not answer")));
        }
        std::thread::sleep(LOOK);
    };
    let line = Unix::join(stream).map_err(not)?;
    let home = home.to_path_buf();
    let open = move |id: &str, folder: &Path| Session::open(&home, "codex", id, folder);
    let mut terminal = Command::new(program);
    terminal.arg("--remote").arg(&address).args(args);
    run(&mut terminal, |over| {
        let _ = Side::new(line, Box::new(open)).run(over);
    })
    .map_err(not)
}

pub fn muse(home: &Path, program: &Path, args: &[OsString]) -> Started {
    let not = |error: io::Error| {
        let words = [("agent", "Muse Code"), ("why", &*error.to_string())];
        fill("start_failed", &words)
    };
    let mut side = super::muse::Side::new(home, program).map_err(not)?;
    let mut terminal = Command::new(program);
    // Muse lets another program join only a session that was opened with this.
    terminal.env("MUSE_EXPERIMENTAL_TUI_MSP_CLIENT", "1");
    run(terminal.args(args), |over| {
        let _ = side.run(over);
    })
    .map_err(not)
}

/// Run the person's terminal, with `side` beside it until it is over. Its exit
/// code is this command's.
fn run(terminal: &mut Command, side: impl FnOnce(&AtomicBool) + Send) -> io::Result<u8> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let over = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let code = runtime.block_on(async {
            // Heard here, so that this command outlives the terminal and cleans up. The
            // terminal gets what is typed itself, and a program it starts has the usual.
            let _keys = (
                signal(SignalKind::interrupt())?,
                signal(SignalKind::quit())?,
            );
            let mut hangup = signal(SignalKind::hangup())?;
            let mut terminate = signal(SignalKind::terminate())?;
            let mut ended = signal(SignalKind::child())?;
            let mut child = terminal.spawn()?;
            scope.spawn(|| side(&over));
            loop {
                if let Some(status) = child.try_wait()? {
                    let signalled = || 128 + status.signal().unwrap_or(0);
                    let code = status.code().unwrap_or_else(signalled);
                    return Ok(u8::try_from(code).unwrap_or(1));
                }
                tokio::select! {
                    _ = ended.recv() => {}
                    _ = hangup.recv() => stop(&child),
                    _ = terminate.recv() => stop(&child),
                }
            }
        });
        over.store(true, Ordering::Relaxed);
        code
    })
}

fn stop(child: &Child) {
    if let Ok(pid) = i32::try_from(child.id()) {
        tree::signal(pid, SIGTERM);
    }
}
