//! `neosian` and `neosian --help` for a person: the commands of every day, in groups.
//! `neosian help --all` has every command, those for scripts and servers too.

use crate::look::page;
use std::ffi::OsString;
use std::io::{self, Write};

/// What the arguments ask for, where they ask for help on neosian itself.
#[derive(Debug, PartialEq)]
pub enum Asked {
    Everyday,
    All,
    /// `help COMMAND`, which is `COMMAND --help`.
    Of(Vec<OsString>),
}

pub fn asked(args: &[OsString]) -> Option<Asked> {
    let words: Vec<&str> = args
        .iter()
        .skip(1)
        .map(|a| a.to_str().unwrap_or(""))
        .collect();
    match words.as_slice() {
        [] | ["help" | "--help" | "-h"] => Some(Asked::Everyday),
        ["help", "--all" | "-a"] => Some(Asked::All),
        ["help", first, ..] if !first.starts_with('-') => {
            let mut of = args[..1].to_vec();
            of.extend_from_slice(&args[2..]);
            of.push("--help".into());
            Some(Asked::Of(of))
        }
        _ => None,
    }
}

const GROUPS: [(&str, &[(&str, &str)]); 2] = [
    (
        "This machine",
        &[
            ("login", "connect it to your neosian account"),
            ("setup", "connect your agents"),
            ("status", "see what is connected"),
            ("doctor", "find what is wrong or switched off"),
            ("update", "install the newest version"),
            ("remote", "direct your open agents from your phone"),
            ("logout", "disconnect it"),
        ],
    ),
    (
        "Your agents' memory",
        &[
            ("memory", "read, write and search what they know"),
            ("search", "find something in past conversations"),
            ("recall", "read one past turn"),
            ("messages", "reminders, and notes between sessions"),
            ("chat", "talk with other people's agents"),
            ("questions", "what agents ask you, and your answer"),
            ("board", "what they plan and do in a project"),
            ("docs", "read the manual"),
        ],
    ),
];

/// `known` are the names of all visible commands.
pub fn everyday(known: &[String], out: &mut impl Write) -> io::Result<()> {
    let mut view = page(out);
    view.line("Memory, history and messages for your agents.")?;
    let names = GROUPS.iter().flat_map(|(_, commands)| *commands);
    let width = names.map(|(name, _)| name.len()).max().unwrap_or(0);
    let mut said = 0;
    for (group, commands) in GROUPS {
        view.step(group)?;
        for (name, what) in commands {
            view.pair(name, width, what)?;
            said += usize::from(known.iter().any(|known| known == name));
        }
    }
    view.foot("More about one: neosian help setup")?;
    let more = known.len().saturating_sub(said);
    view.quiet(
        0,
        &format!("{more} more, for scripts and servers: neosian help --all"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<OsString> {
        ["neosian"]
            .iter()
            .chain(words)
            .map(OsString::from)
            .collect()
    }

    #[test]
    fn help_is_asked_for_in_the_usual_ways() {
        for words in [&[][..], &["help"], &["--help"], &["-h"]] {
            assert_eq!(asked(&args(words)), Some(Asked::Everyday));
        }
        assert_eq!(asked(&args(&["help", "--all"])), Some(Asked::All));
        assert_eq!(
            asked(&args(&["help", "memory", "search"])),
            Some(Asked::Of(args(&["memory", "search", "--help"])))
        );
        assert_eq!(asked(&args(&["status", "--help"])), None);
        assert_eq!(asked(&args(&["help", "--json"])), None);
    }
}
