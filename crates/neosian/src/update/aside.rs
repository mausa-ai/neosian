//! Windows writes over no file that a program runs from, and `neosian update` runs
//! from the file it replaces, as does every open `neosian mcp`. It does allow a
//! rename: the running program moves aside, and a copy stands in its place until the
//! updater writes the new release there. On Unix the new file takes the name and the
//! programs that run keep the old one.

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

const MARK: &str = ".previous-";

/// Moves the running `program` aside. A copy stays, so an agent that starts neosian
/// meanwhile finds one, and a failed update leaves the installed release as it was.
pub fn make_way(program: &Path) -> io::Result<()> {
    clear(program);
    let old = (0..)
        .map(|number| aside(program, number))
        .find(|path| !path.exists())
        .expect("one of all numbers is free");
    fs::rename(program, &old)?;
    if let Err(error) = fs::copy(&old, program) {
        let _ = fs::remove_file(program);
        fs::rename(&old, program)?;
        return Err(error);
    }
    Ok(())
}

/// Removes what earlier updates moved aside. What still runs stays for the next one.
fn clear(program: &Path) {
    let Some(entries) = program.parent().and_then(|dir| fs::read_dir(dir).ok()) else {
        return;
    };
    for entry in entries.flatten() {
        if number(program, &entry.file_name()).is_some() {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn aside(program: &Path, number: u32) -> PathBuf {
    let (stem, end) = parts(program);
    program.with_file_name(format!("{stem}{MARK}{number}{end}"))
}

fn number(program: &Path, name: &OsStr) -> Option<u32> {
    let (stem, end) = parts(program);
    name.to_str()?
        .strip_prefix(&stem)?
        .strip_prefix(MARK)?
        .strip_suffix(&end)?
        .parse()
        .ok()
}

fn parts(program: &Path) -> (String, String) {
    let text = |part: Option<&OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let end = program
        .extension()
        .map(|end| format!(".{}", text(Some(end))));
    (text(program.file_stem()), end.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Scratch;

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_copy_stands_in_and_the_next_update_clears_what_was_moved() {
        let scratch = Scratch::new("update-aside");
        for name in [
            "neosian.exe",
            "neosian-update.exe",
            "neosian.previous-7.exe",
            "neosian.previous-mine.exe",
        ] {
            scratch.plant(&format!("bin/{name}"), name);
        }
        let dir = scratch.path().join("bin");
        let program = dir.join("neosian.exe");
        make_way(&program).unwrap();
        let expected = [
            "neosian-update.exe",
            "neosian.exe",
            "neosian.previous-0.exe",
            "neosian.previous-mine.exe",
        ];
        assert_eq!(names(&dir), expected);
        assert_eq!(fs::read_to_string(&program).unwrap(), "neosian.exe");
        fs::write(&program, "newer").unwrap();
        make_way(&program).unwrap();
        assert_eq!(names(&dir), expected);
        assert_eq!(fs::read_to_string(aside(&program, 0)).unwrap(), "newer");
        assert!(make_way(&dir.join("missing.exe")).is_err());
    }

    /// A program that runs can be moved aside twice, also where its file cannot be
    /// written or removed.
    #[test]
    fn a_running_program_makes_way_more_than_once() {
        let scratch = Scratch::new("update-running");
        scratch.plant("bin/keep", "");
        let shell = if cfg!(windows) { "cmd.exe" } else { "sh" };
        let (source, wait): (PathBuf, &[&str]) = if cfg!(windows) {
            let system = std::env::var("SystemRoot").unwrap();
            (
                Path::new(&system).join("System32/cmd.exe"),
                &["/d", "/c", "set /p x="],
            )
        } else {
            ("/bin/sh".into(), &["-c", "read x"])
        };
        let program = scratch.path().join("bin").join(shell);
        fs::copy(source, &program).unwrap();
        let mut running: Vec<_> = (0..2)
            .map(|_| {
                let child = std::process::Command::new(&program)
                    .args(wait)
                    .stdin(std::process::Stdio::piped())
                    .spawn()
                    .unwrap();
                make_way(&program).unwrap();
                fs::write(&program, fs::read(aside(&program, 0)).unwrap()).unwrap();
                child
            })
            .collect();
        for child in &mut running {
            assert!(child.try_wait().unwrap().is_none(), "it still runs");
            child.kill().unwrap();
            child.wait().unwrap();
        }
    }
}
