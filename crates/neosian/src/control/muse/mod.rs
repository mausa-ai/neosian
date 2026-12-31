//! Muse Code: its terminal keeps the session, and lets another program of the same
//! user join it when it was started for that. Muse says which sessions run; the one
//! that this terminal shows is found by when and where it began.

mod asks;
mod items;
mod open;
mod talk;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Deserialize;

use super::kept::hex;
use super::pipe::Pipe;
use super::rpc::Wire;
use super::session::Session;
use super::words::say;
use crate::chat::crypto::sha256;
use crate::store::fileio::{private, private_mkdir};
use talk::Talk;

/// How long Muse may take to say which sessions run.
const LISTS: Duration = Duration::from_secs(20);
const WAIT: Duration = Duration::from_millis(100);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    session_id: String,
    #[serde(default)]
    workspace_label: String,
    #[serde(default)]
    opened_by: String,
    #[serde(default)]
    attachable: bool,
    /// A side chat names the session it belongs to.
    #[serde(default)]
    side_of: Option<String>,
}

#[derive(Deserialize)]
struct Rows {
    sessions: Vec<Row>,
}

/// A session that no other process of neosian follows, while this is held. Its
/// file goes with it, and only its holder removes it.
struct Claim(PathBuf, File);

impl Claim {
    fn take(home: &Path, id: &str) -> Option<Self> {
        let folder = home.join("login/remote-muse");
        let path = folder.join(hex(&sha256(id.as_bytes())));
        private_mkdir(&folder).ok()?;
        let mut options = private();
        options.read(true).write(true).create(true).truncate(false);
        Self::hold(path, |path| options.open(path))
    }

    /// Lock the file that `open` finds at `path`. The holder before may remove it
    /// between the two. The lock is then on a file that no other process finds,
    /// and holds nobody off.
    fn hold(path: PathBuf, mut open: impl FnMut(&Path) -> io::Result<File>) -> Option<Self> {
        loop {
            let file = open(&path).ok()?;
            file.try_lock().ok()?;
            if is_at(&file, &path) {
                return Some(Self(path, file));
            }
        }
    }
}

/// Whether `path` still leads to the file that is open.
fn is_at(file: &File, path: &Path) -> bool {
    let one = |found: io::Result<fs::Metadata>| found.ok().map(|at| (at.dev(), at.ino()));
    one(file.metadata()).is_some_and(|open| one(fs::symlink_metadata(path)) == Some(open))
}

impl Drop for Claim {
    fn drop(&mut self) {
        // While it is locked: whoever opened it before finds out once it has the lock.
        let _ = fs::remove_file(&self.0);
        let _ = self.1.unlock();
    }
}

impl Row {
    /// Whether a terminal shows it, and lets others in.
    fn shown(&self) -> bool {
        self.attachable && self.opened_by == "tui" && self.side_of.is_none()
    }
}

/// Which session to follow first: one that began since, in this folder if there is one.
fn next<'a>(rows: &'a [Row], before: &BTreeSet<String>, label: &str) -> Vec<&'a Row> {
    let fits = |row: &&Row| row.shown() && !before.contains(&row.session_id);
    let mut found: Vec<&Row> = rows.iter().filter(fits).collect();
    found.sort_by_key(|row| (row.workspace_label != label, row.session_id.clone()));
    found
}

pub struct Side {
    home: PathBuf,
    program: PathBuf,
    label: String,
    list: Pipe,
    rows: Vec<Row>,
    before: BTreeSet<String>,
}

impl Side {
    /// Learn what runs already. The terminal starts after this.
    pub fn new(home: &Path, program: &Path) -> io::Result<Self> {
        let mut command = Command::new(program);
        let mut list = Pipe::start(command.args(["sessions", "--json", "--watch"]))?;
        let none = || io::Error::other(say("start_lists"));
        let first = list.next(LISTS).ok().flatten().ok_or_else(none)?;
        let rows = serde_json::from_str::<Rows>(&first).map_err(|_| none())?;
        let rows = rows.sessions;
        let here = std::env::current_dir()?;
        let label = here.file_name().unwrap_or_default().to_string_lossy();
        Ok(Self {
            home: home.into(),
            program: program.into(),
            label: label.into_owned(),
            list,
            before: rows.iter().map(|row| row.session_id.clone()).collect(),
            rows,
        })
    }

    /// Follow the session that the terminal shows until the terminal is over.
    pub fn run(&mut self, over: &AtomicBool) -> io::Result<()> {
        let mut now: Option<(Talk<Pipe>, Claim)> = None;
        let home = self.home.clone();
        let mut open = |id: &str, folder: &Path| Session::open(&home, "muse-code", id, folder);
        let mut result = Ok(());
        while result.is_ok() && !over.load(Ordering::Relaxed) {
            let wait = if now.is_some() { Duration::ZERO } else { WAIT };
            let listed = self
                .list
                .next(wait)
                .map(|line| self.listed(line.as_deref()));
            let Some((talk, _)) = &mut now else {
                now = self.join();
                result = listed.map(drop);
                continue;
            };
            let mut looked = listed.as_deref().unwrap_or_default().iter();
            let runs = self.rows.iter().any(|row| row.session_id == talk.id);
            let goes = runs
                && looked.all(|id| talk.look_at(id).is_ok())
                && talk.step(WAIT, &mut open).is_ok();
            if !goes || talk.moved.is_some() {
                talk.close();
                let moved = talk.moved.take();
                // It stays loaded until this lets go of it, which must come first.
                drop(now.take());
                now = moved.and_then(|id| self.follow(&id));
            }
            result = listed.map(drop);
        }
        if let Some((talk, _)) = &mut now {
            talk.close();
        }
        result
    }

    /// A new list, and which sessions a terminal shows since.
    fn listed(&mut self, line: Option<&str>) -> Vec<String> {
        let Some(Ok(Rows { sessions })) = line.map(serde_json::from_str) else {
            return vec![];
        };
        let old = std::mem::replace(&mut self.rows, sessions);
        let is_in = |rows: &[Row], id: &str| rows.iter().any(|row| row.session_id == id);
        self.before.retain(|id| is_in(&self.rows, id));
        let new = self.rows.iter().filter(|row| row.shown());
        let new = new.filter(|row| !is_in(&old, &row.session_id));
        new.map(|row| row.session_id.clone()).collect()
    }

    fn join(&self) -> Option<(Talk<Pipe>, Claim)> {
        let mut rows = next(&self.rows, &self.before, &self.label).into_iter();
        rows.find_map(|row| self.follow(&row.session_id))
    }

    fn follow(&self, id: &str) -> Option<(Talk<Pipe>, Claim)> {
        let claim = Claim::take(&self.home, id)?;
        let mut command = Command::new(&self.program);
        command.args(["attach", "--stdio", id]);
        let talk = Pipe::start(&mut command).and_then(|line| Talk::new(line, id));
        talk.ok().map(|talk| (talk, claim))
    }
}
