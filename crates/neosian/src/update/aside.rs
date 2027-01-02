//! Puts the next program in the place of the one that runs. Windows writes over no
//! file that a program runs from, and `neosian update` runs from the file it
//! replaces, as does every open `neosian mcp`. It does allow a rename: there the
//! running program moves aside first. On Unix the new file takes the name in one step
//! and the programs that run keep the old one.

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

const MARK: &str = ".previous-";

/// The next program is whole beside the old one before anything moves, so an agent
/// that starts neosian meanwhile gets one or the other. On Windows there is none
/// between two renames.
pub fn swap(next: &Path, program: &Path) -> io::Result<()> {
    let (stem, end) = parts(program);
    let beside = program.with_file_name(format!("{stem}.next{end}"));
    let result = copy(next, &beside).and_then(|()| {
        if cfg!(windows) {
            exchange(&beside, program)
        } else {
            fs::rename(&beside, program)
        }
    });
    if result.is_err() {
        let _ = fs::remove_file(&beside);
    }
    result.map_err(|error| {
        let words = format!("{} cannot be replaced: {error}", program.display());
        io::Error::new(error.kind(), words)
    })
}

/// What the person calls leads to the program again, if it is a file of its own.
pub fn link(called: &Path, program: &Path) -> io::Result<()> {
    if called.canonicalize()? == program.canonicalize()? {
        return Ok(());
    }
    #[cfg(unix)]
    {
        let beside = called.with_file_name("neosian.next");
        let _ = fs::remove_file(&beside);
        std::os::unix::fs::symlink(program, &beside)?;
        fs::rename(&beside, called)?;
    }
    Ok(())
}

fn copy(next: &Path, beside: &Path) -> io::Result<()> {
    fs::copy(next, beside)?;
    fs::File::options().write(true).open(beside)?.sync_all()
}

/// Moves the running `program` aside and `beside` to its name.
fn exchange(beside: &Path, program: &Path) -> io::Result<()> {
    clear(program);
    let old = (0..)
        .map(|number| aside(program, number))
        .find(|path| !path.exists())
        .expect("one of all numbers is free");
    fs::rename(program, &old)?;
    fs::rename(beside, program).inspect_err(|_| {
        let _ = fs::rename(&old, program);
    })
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
    fn the_old_one_moves_aside_and_the_next_update_clears_it() {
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
        let expected = [
            "neosian-update.exe",
            "neosian.exe",
            "neosian.previous-0.exe",
            "neosian.previous-mine.exe",
        ];
        for (before, now) in [("neosian.exe", "newer"), ("newer", "newest")] {
            scratch.plant("bin/neosian.next.exe", now);
            exchange(&dir.join("neosian.next.exe"), &program).unwrap();
            assert_eq!(names(&dir), expected);
            assert_eq!(fs::read_to_string(&program).unwrap(), now);
            assert_eq!(fs::read_to_string(aside(&program, 0)).unwrap(), before);
        }
        // What cannot come leaves the old one where it is.
        assert!(exchange(&dir.join("missing.exe"), &program).is_err());
        assert_eq!(fs::read_to_string(&program).unwrap(), "newest");
    }

    #[test]
    fn a_swap_that_fails_leaves_nothing_behind() {
        let scratch = Scratch::new("update-swap");
        scratch.plant("bin/neosian", "old");
        scratch.plant("new/neosian", "new");
        let (bin, next) = (scratch.path().join("bin"), scratch.path().join("new"));
        swap(&next.join("neosian"), &bin.join("neosian")).unwrap();
        assert_eq!(fs::read_to_string(bin.join("neosian")).unwrap(), "new");
        let error = swap(&next.join("missing"), &bin.join("neosian")).unwrap_err();
        assert!(error.to_string().contains("cannot be replaced"), "{error}");
        assert!(!names(&bin).iter().any(|name| name.contains("next")));
    }

    /// What the next test starts: a system program does not work as a copy.
    #[cfg(windows)]
    #[test]
    #[ignore = "a program that waits, not a test"]
    fn a_program_that_waits() {
        println!("\nready");
        io::stdin().read_line(&mut String::new()).unwrap();
    }

    /// Only Windows refuses to write or remove the file of a program that runs.
    #[cfg(windows)]
    #[test]
    fn a_running_program_makes_way_more_than_once() {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};

        let scratch = Scratch::new("update-running");
        scratch.plant("bin/keep", "");
        let program = scratch.path().join("bin/neosian.exe");
        let next = std::env::current_exe().unwrap();
        fs::copy(&next, &program).unwrap();
        let waits = concat!(module_path!(), "::a_program_that_waits");
        let (_, waits) = waits.split_once("::").unwrap();
        let mut running: Vec<_> = (0..2)
            .map(|_| {
                let mut child = Command::new(&program)
                    .args([waits, "--exact", "--ignored", "--nocapture"])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()
                    .unwrap();
                let mut said = BufReader::new(child.stdout.as_mut().unwrap()).lines();
                assert!(said.any(|line| line.unwrap() == "ready"));
                assert!(fs::write(&program, "newer").is_err(), "it is in use");
                swap(&next, &program).unwrap();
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
