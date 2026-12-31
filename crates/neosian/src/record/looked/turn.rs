//! Which turn a picture belongs to. It waits in the folder of its conversation while its
//! turn is open, in a folder of the turn's own once that is closed, and in one with the
//! number of the turn once the store has it. Only from there it leaves the computer
//! (`chat/looked.rs`): so nothing goes of a turn that is paused, dropped or refused, and
//! whoever erases a turn can name everything that belongs to it.

use std::collections::HashSet;
use std::io;
use std::path::Path;
use std::time::Duration;

use crate::chat::looked::{folder, listed, number, numbered};
use crate::record::landing::aside::openings;
use crate::record::landing::draft::draft_id;
use crate::record::landing::lock;
use crate::record::landing::queue::Queue;
use crate::record::spool::Spool;
use crate::store::fileio::{private_mkdir, remove_file, remove_tree};

const TREE: &str = "profile-spool";
/// What belongs to no turn is no longer about to get one after this.
const LEFT: Duration = Duration::from_secs(60 * 60);

/// Only a profile's recorder puts pictures aside.
fn home(tree: &Path) -> Option<&Path> {
    tree.parent().filter(|_| tree.ends_with(TREE))
}

fn move_all(from: &Path, to: &Path) -> io::Result<()> {
    let names = listed(from, false);
    if names.is_empty() {
        return Ok(());
    }
    private_mkdir(to)?;
    names
        .iter()
        .try_for_each(|name| std::fs::rename(from.join(name), to.join(name)))
}

/// The open turn of `id` closes, and `line` is the first of it, which no other turn has.
/// The caller holds the lock of the session, so no picture comes meanwhile.
pub fn closes(tree: &Path, id: &str, line: &str) {
    let Some(folder) = home(tree).map(|home| folder(home, id)) else {
        return;
    };
    if move_all(&folder, &folder.join(draft_id(id, line))).is_err() {
        // Rather none than under the next turn.
        for name in listed(&folder, false) {
            let _ = remove_file(&folder.join(name));
        }
    }
}

/// The store has the turn as number `turn`. This comes before the turn leaves the queue, so
/// that it is done again when it was cut short.
pub fn landed(tree: &Path, id: &str, line: &str, turn: u64) {
    if let Some(folder) = home(tree).map(|home| folder(home, id)) {
        let from = folder.join(draft_id(id, line));
        let _ = move_all(&from, &folder.join(numbered(turn)));
        let _ = std::fs::remove_dir(from); // Only when it is empty.
    }
}

/// The person dropped the turn.
pub fn dropped(tree: &Path, id: &str, line: Option<&str>) -> io::Result<()> {
    match (home(tree), line) {
        (Some(home), Some(line)) => remove_tree(&folder(home, id).join(draft_id(id, line))),
        _ => Ok(()),
    }
}

/// Remove what belongs to a turn that went without being stored, as the keep limit lets
/// old ones go.
pub fn tidy(home: &Path) {
    let tree = home.join(TREE);
    for id in listed(&folder(home, ""), true) {
        let folder = folder(home, &id);
        let old = |name: &String| {
            let changed = folder.join(name).metadata().and_then(|of| of.modified());
            changed.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > LEFT))
        };
        let open = Spool::new(&tree).file(&id).exists();
        let mut left = listed(&folder, false);
        left.retain(|name| !open && old(name));
        // When its turns cannot be read, or one is just being moved, everything stays.
        let queue = Queue::new(&tree);
        if let Ok(Some(held)) = queue.try_lock(&id) {
            if let Ok(lines) = openings(&queue, &id) {
                let turns: HashSet<_> = lines.iter().map(|line| draft_id(&id, line)).collect();
                let mut more = listed(&folder, true);
                more.retain(|name| number(name).is_none() && !turns.contains(name) && old(name));
                left.extend(more);
            }
            let _ = lock::tidy(held);
        }
        for name in left {
            let _ = remove_tree(&folder.join(&name)).or_else(|_| remove_file(&folder.join(name)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::landing::draft::opening_line;
    use crate::store::time::Stamp;
    use crate::testing::Scratch;
    use std::fs;
    use std::path::PathBuf;

    /// The first line of a closed turn.
    fn line() -> String {
        opening_line(Stamp::parse("2026-12-31T20:00:00Z").unwrap(), "1")
    }

    /// A picture, or a folder of a turn with one, of conversation `w-1`.
    fn put(home: &Path, name: &str) -> PathBuf {
        let file = folder(home, "w-1").join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, b"{}").unwrap();
        file
    }

    #[test]
    fn it_goes_from_the_open_turn_to_the_stored_one() {
        let scratch = Scratch::new("looked-turn");
        let (home, tree) = (scratch.path(), scratch.path().join(TREE));
        put(home, "01-00");
        closes(&tree, "w-1", &line());
        // The next turn is open, and its pictures stay with it.
        let next = put(home, "02-00");
        let closed = folder(home, "w-1").join(draft_id("w-1", &line()));
        assert_eq!(listed(&closed, false), ["01-00"]);
        landed(&tree, "w-1", &line(), 7);
        assert!(!closed.exists() && next.exists());
        let stored = folder(home, "w-1").join(numbered(7));
        assert_eq!(listed(&stored, false), ["01-00"]);
        assert_eq!(number("turn-7"), Some(7));
        assert_eq!(number(&draft_id("w-1", &line())), None);
        // Dropped before it was stored: nothing is left of that one.
        closes(&tree, "w-1", &line());
        dropped(&tree, "w-1", Some(&line())).unwrap();
        assert_eq!(listed(&folder(home, "w-1"), true), ["turn-7"]);
        assert!(listed(&folder(home, "w-1"), false).is_empty());
        // A plain recorder has no pictures, and its folder is not looked at.
        closes(&home.join("spool"), "w-1", &line());
    }

    #[cfg(unix)]
    #[test]
    fn what_belongs_to_no_turn_goes_after_a_while() {
        let age = |path: &Path| {
            let old = std::time::SystemTime::now() - LEFT - Duration::from_secs(5);
            fs::File::open(path).unwrap().set_modified(old).unwrap();
        };
        let scratch = Scratch::new("looked-tidy");
        let (home, tree) = (scratch.path(), scratch.path().join(TREE));
        let gone = draft_id("w-1", "a turn that went");
        let held = draft_id("w-1", &line());
        let names = ["01-00", "02-00"];
        let files = names.map(|name| put(home, name));
        let closed = [&*gone, &held, "turn-3"].map(|turn| put(home, &format!("{turn}/03-00")));
        let there = Queue::new(&tree).held_dir("w-1");
        fs::create_dir_all(&there).unwrap();
        fs::write(there.join("1.jsonl"), line() + "\n").unwrap();
        fs::write(there.join("1.state"), "{}").unwrap();
        // All are young.
        tidy(home);
        assert!(files.iter().chain(&closed).all(|file| file.exists()));
        age(&files[0]);
        closed.iter().for_each(|file| age(file.parent().unwrap()));
        // An open turn can be as long as it likes.
        let open = Spool::new(&tree).file("w-1");
        fs::write(&open, "{}\n").unwrap();
        tidy(home);
        assert!(files[0].exists() && !closed[0].exists());
        fs::remove_file(&open).unwrap();
        tidy(home);
        assert!(!files[0].exists() && files[1].exists());
        assert!(closed[1].exists() && closed[2].exists());
    }
}
