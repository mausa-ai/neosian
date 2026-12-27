//! Whether a reminder may start a turn on this machine: off until the person
//! turns it on here, and off everywhere when they said so for the account.

use std::io;
use std::path::{Path, PathBuf};

use crate::store::fileio::{atomic_write, private_mkdir};

/// Modes in which a tool runs, or is refused, without the person being asked.
const UNASKED: [&str; 3] = ["auto", "bypassPermissions", "dontAsk"];

#[derive(Clone, Copy, PartialEq)]
pub enum Switch {
    Off,
    On,
    /// Also sessions that ask nobody, or do not say whether they do.
    Unasked,
}

fn at(home: &Path, name: &str) -> PathBuf {
    home.join("reminders").join(name)
}

fn keep(path: &Path, text: Option<&str>) -> io::Result<()> {
    let Some(text) = text else {
        return match std::fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    };
    private_mkdir(path.parent().expect("a file of the home"))?;
    atomic_write(path, text, true)
}

impl Switch {
    pub fn of(home: &Path) -> Self {
        if at(home, "wake-refused").exists() {
            return Self::Off;
        }
        match std::fs::read_to_string(at(home, "wake")) {
            Err(_) => Self::Off,
            Ok(text) if text.trim() == "unasked" => Self::Unasked,
            Ok(_) => Self::On,
        }
    }

    pub fn set(self, home: &Path) -> io::Result<()> {
        let text = match self {
            Self::Off => None,
            Self::On => Some("on"),
            Self::Unasked => Some("unasked"),
        };
        keep(&at(home, "wake"), text)
    }

    pub fn admits(self, mode: &str) -> bool {
        match self {
            Self::Off => false,
            Self::On => !mode.is_empty() && !UNASKED.contains(&mode),
            Self::Unasked => true,
        }
    }
}

/// What a listener last heard of the person's choice for the whole account. It
/// is kept for the clients that have no listener.
pub fn account(home: &Path, allowed: bool) {
    let path = at(home, "wake-refused");
    if path.exists() == allowed {
        let _ = keep(&path, (!allowed).then_some(""));
    }
}

/// Whether the person turned it off for the whole account.
pub fn refused(home: &Path) -> bool {
    at(home, "wake-refused").exists()
}
