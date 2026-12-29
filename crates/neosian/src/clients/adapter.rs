//! A plugin or extension of ours that a client finds by its directory: plain
//! files, one of which names the neosian it starts.

use super::files::{self, Failure};
use serde_json::json;
use std::{fs, path::PathBuf};

const EXECUTABLE: &str = "__NEOSIAN__";

pub struct Adapter {
    pub place: PathBuf,
    pub files: Vec<(&'static str, &'static str)>,
}

impl Adapter {
    /// The files as they start `executable`.
    fn made(&self, executable: &str) -> impl Iterator<Item = (PathBuf, String)> {
        let quoted = json!(executable).to_string();
        let files = self.files.iter();
        files.map(move |(name, text)| (self.place.join(name), text.replace(EXECUTABLE, &quoted)))
    }

    pub fn owned(&self) -> Vec<PathBuf> {
        let names = self.files.iter().map(|(name, _)| name);
        names.map(|name| self.place.join(name)).collect()
    }

    pub fn write(&self, executable: &str) -> Result<(), Failure> {
        for (path, text) in self.made(executable) {
            files::write_text(&path, &text)?;
        }
        Ok(())
    }

    /// Take our files out. Only an empty directory goes; anything else stays.
    pub fn remove(&self) {
        for path in self.owned() {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir(&self.place);
    }

    /// The neosian that the installed files start, when they are there.
    pub fn executable(&self) -> Option<String> {
        let is_it = |text: &str| text.contains(EXECUTABLE);
        let (name, _) = self.files.iter().find(|(_, text)| is_it(text))?;
        let text = fs::read_to_string(self.place.join(name)).ok()?;
        let line = text
            .lines()
            .find_map(|line| line.strip_prefix("const NEOSIAN = "))?;
        serde_json::from_str(line.trim_end_matches(';')).ok()
    }

    /// Whether they are this release's.
    pub fn is_current(&self, executable: &str) -> bool {
        self.made(executable)
            .all(|(path, text)| fs::read_to_string(path).is_ok_and(|found| found == text))
    }
}
