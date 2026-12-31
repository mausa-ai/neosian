//! What goes wrong, as a person's terminal shows it. Every verb writes `error: ` and
//! `hint: ` lines to stderr, which programs and agents read. Where the output is rich they
//! stand in a frame together; every other line passes as it is.

use super::{Panel, Style, Tone, View};
use std::io::{self, Write};

const TITLE: &str = "That did not work";

pub struct Alarm<W: Write> {
    out: W,
    style: Style,
    /// An error whose hints may still come.
    said: Vec<u8>,
    /// Whether the next byte begins a line.
    fresh: bool,
}

impl<W: Write> Alarm<W> {
    pub fn new(out: W, style: Style) -> Self {
        Self {
            out,
            style,
            said: Vec::new(),
            fresh: true,
        }
    }

    /// The error that was collected, in its frame.
    pub fn show(&mut self) -> io::Result<()> {
        let said = std::mem::take(&mut self.said);
        if said.is_empty() {
            return Ok(());
        }
        self.fresh = true;
        View::new(&mut self.out, self.style).panel(&framed(&String::from_utf8_lossy(&said)))
    }
}

/// `error: [code] what`, its further lines and its hints. The error may repeat what a host
/// said, so nothing in it stands out; the hints are neosian's own.
fn framed(said: &str) -> Panel {
    let mut lines = said.lines();
    let first = lines.next().unwrap_or_default();
    let mut first = first.strip_prefix("error: ").unwrap_or(first);
    let mut panel = Panel::new(Tone::Wrong, TITLE);
    if let Some((code, what)) = first
        .strip_prefix('[')
        .and_then(|rest| rest.split_once("] "))
        && !code.contains(' ')
    {
        panel = panel.foot(code);
        first = what;
    }
    panel = panel.theirs(first);
    let mut hinted = false;
    for line in lines {
        panel = match line.strip_prefix("hint: ") {
            Some(hint) if hinted => panel.say(hint),
            Some(hint) => {
                hinted = true;
                panel.gap().say(hint)
            }
            None => panel.theirs(line),
        };
    }
    panel
}

/// A verb's own word for what went wrong.
pub(super) fn failed(text: &str) -> Panel {
    Panel::new(Tone::Wrong, TITLE).theirs(&capital(text))
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().into_iter().flat_map(char::to_uppercase);
    first.collect::<String>() + chars.as_str()
}

/// A command line that cannot be read, as clap says it: the reason, a tip, how it is used.
pub fn misread(said: &str) -> Panel {
    let mut panel = Panel::new(Tone::Wrong, "That is not a command");
    for (n, part) in said.trim().split("\n\n").enumerate() {
        let part = part.strip_prefix("error: ").unwrap_or(part);
        for line in part.lines().map(str::trim).filter(|line| !line.is_empty()) {
            panel = match line.strip_prefix("Usage: ") {
                // Of the whole program that says nothing.
                Some(usage) if usage.contains("<COMMAND>") => panel,
                Some(usage) => panel.gap().say(usage),
                None if n > 0 && line.starts_with("tip: ") => {
                    panel.gap().theirs(&capital(&line[5..]))
                }
                None if line.starts_with("For more information") => panel,
                None => panel.theirs(&capital(line)),
            };
        }
    }
    panel.gap().say("What there is: neosian help")
}

impl<W: Write> Write for Alarm<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if !self.style.rich {
            return self.out.write(bytes);
        }
        if !self.said.is_empty() {
            if !self.said.ends_with(b"\n") || bytes.starts_with(b"hint: ") {
                self.said.extend_from_slice(bytes);
                return Ok(bytes.len());
            }
            self.show()?;
        }
        if self.fresh && bytes.starts_with(b"error: ") {
            self.said.extend_from_slice(bytes);
            return Ok(bytes.len());
        }
        self.out.write_all(bytes)?;
        if let Some(last) = bytes.last() {
            self.fresh = *last == b'\n';
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

impl<W: Write> Drop for Alarm<W> {
    fn drop(&mut self) {
        let _ = self.show();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RICH: Style = Style {
        rich: true,
        width: 60,
        ..Style::PLAIN
    };

    fn shown(style: Style, say: impl FnOnce(&mut Alarm<&mut Vec<u8>>)) -> String {
        let mut out = Vec::new();
        say(&mut Alarm::new(&mut out, style));
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn an_error_and_its_hints_stand_in_one_frame() {
        // It comes in pieces, as the errors of the program do.
        let (code, what) = ("invalid_host", "the host\u{1b}[2J is gone");
        let hint = "run neosian doctor";
        let text = shown(RICH, |err| {
            writeln!(err, "looking").unwrap();
            writeln!(err, "error: [{code}] {what}").unwrap();
            writeln!(err, "hint: {hint}").unwrap();
            writeln!(err, "done").unwrap();
        });
        assert_eq!(
            text,
            "looking\n\
             ╭─ That did not work ──────────────────────────────────────╮\n\
             │  the host is gone                                        │\n\
             │                                                          │\n\
             │  run neosian doctor                                      │\n\
             ╰─────────────────────────────────────────── invalid_host ─╯\n\
             done\n"
        );
    }

    #[test]
    fn programs_and_pipes_get_the_lines_as_they_are() {
        let (what, hint) = ("a", "b");
        let text = shown(Style::PLAIN, |err| {
            writeln!(err, "error: {what}\nhint: {hint}").unwrap();
        });
        assert_eq!(text, "error: a\nhint: b\n");
    }

    #[test]
    fn what_only_mentions_an_error_passes_and_a_second_one_gets_its_own_frame() {
        let text = shown(RICH, |err| {
            write!(err, "  ").unwrap();
            writeln!(err, "error: inside a line").unwrap();
            writeln!(err, "error: one").unwrap();
            writeln!(err, "error: two").unwrap();
        });
        assert!(text.starts_with("  error: inside a line\n╭"));
        assert_eq!(text.matches(TITLE).count(), 2);
    }

    #[test]
    fn a_misread_command_says_what_is_near_it() {
        let said = "error: unrecognized subcommand 'statsu'\n\n  tip: a similar subcommand exists: 'status'\n\nUsage: neosian <COMMAND>\n\nFor more information, try '--help'.\n";
        let mut out = Vec::new();
        View::new(&mut out, RICH).panel(&misread(said)).unwrap();
        let text = String::from_utf8(out).unwrap();
        for part in [
            "Unrecognized subcommand 'statsu'",
            "A similar subcommand exists",
            "neosian help",
        ] {
            assert!(text.contains(part), "{text}");
        }
        assert!(!text.contains("--help") && !text.contains("<COMMAND>"));
    }
}
