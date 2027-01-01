//! What Antigravity answers. Its hooks tell of each step but not of its words, so those
//! are read from its own file of the conversation, which the hooks name.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use rustix::fs::OFlags;
use serde_json::Value;

use crate::record::readers::agy_window::canonical;

/// The most that one look reads.
const LOOK: u64 = 4 << 20;

/// The words of one conversation, each told once.
pub struct Words {
    path: PathBuf,
    /// Read up to here. Only whole lines count.
    at: u64,
    /// Steps before this one were there before neosian was.
    from: u64,
}

impl Words {
    /// The file that a hook named, if it is the one this conversation has.
    pub fn of(user: &Path, session: &str, named: &str) -> Option<Self> {
        let path = canonical(user, session);
        let given = named
            .strip_prefix("~/")
            .map_or_else(|| PathBuf::from(named), |rest| user.join(rest));
        (given == path).then_some(Self {
            path,
            at: 0,
            from: 0,
        })
    }

    /// A turn begins after so many steps.
    pub fn begins(&mut self, steps: u64) {
        self.from = self.from.max(steps);
    }

    fn open(&self) -> Option<File> {
        let flags = i32::try_from(OFlags::NOFOLLOW.bits()).ok()?;
        let mut options = OpenOptions::new();
        let mut file = options
            .read(true)
            .custom_flags(flags)
            .open(&self.path)
            .ok()?;
        let about = file.metadata().ok()?;
        // It only grows.
        if !about.is_file() || about.len() <= self.at {
            return None;
        }
        file.seek(SeekFrom::Start(self.at)).ok()?;
        Some(file)
    }

    /// What the agent said since the last look: the step and its words.
    pub fn new_ones(&mut self) -> Vec<(u64, String)> {
        let Some(file) = self.open() else {
            return vec![];
        };
        let mut lines = BufReader::new(file.take(LOOK));
        let (mut found, mut line) = (vec![], vec![]);
        while lines
            .read_until(b'\n', &mut line)
            .is_ok_and(|read| read > 0)
        {
            if line.last() != Some(&b'\n') {
                // One that is longer than a look is passed over.
                if line.len() as u64 == LOOK {
                    self.at += LOOK;
                }
                break;
            }
            self.at += line.len() as u64;
            let step: Value = serde_json::from_slice(&line).unwrap_or_default();
            line.clear();
            let index = step["step_index"].as_u64().unwrap_or(0);
            let words = step["content"].as_str().unwrap_or("").trim();
            let told = step["type"] == "PLANNER_RESPONSE" && step["status"] == "DONE";
            if told && index >= self.from && !words.is_empty() {
                found.push((index, words.to_owned()));
            }
        }
        found
    }
}
