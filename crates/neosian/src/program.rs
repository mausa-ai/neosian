//! Where this program is on disk, also after an update replaced its file.

use std::io;
use std::path::{Path, PathBuf};

/// What Linux adds to a running program's path once its file is replaced.
const REPLACED: &str = " (deleted)";

/// The path that starts this program again: the one to run, to register with
/// an agent, or to show in a command.
pub fn path() -> io::Result<PathBuf> {
    std::env::current_exe().map(|path| match unmarked(&path.to_string_lossy()) {
        // A file may really carry such a name; then it is that file.
        Some(kept) if !path.exists() => kept.into(),
        _ => path,
    })
}

/// The path meant by one that was saved with that mark, by a neosian before
/// 3.7.1 that ran while an update replaced it.
pub fn unmarked(path: &str) -> Option<&str> {
    path.strip_suffix(REPLACED)
        .filter(|kept| Path::new(kept).is_absolute())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_is_dropped_only_from_the_end_of_an_absolute_path() {
        let root = if cfg!(windows) { r"C:\bin" } else { "/bin" };
        let program = format!("{root}/neosian");
        assert_eq!(unmarked(&format!("{program} (deleted)")), Some(&*program));
        assert_eq!(unmarked(&program), None);
        assert_eq!(unmarked("neosian (deleted)"), None);
        assert_eq!(unmarked(&format!("{root} (deleted)/neosian")), None);
    }

    #[test]
    fn this_program_is_a_file_that_runs() {
        assert!(path().unwrap().is_file());
    }
}
