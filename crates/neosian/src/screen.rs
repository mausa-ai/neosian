//! A command's normal output. On a terminal, what a document, a message or a title
//! brings along to steer it (escape sequences, control characters, hidden or
//! direction-changing characters) is left out; in a pipe every byte stays.

use crate::login::terminal::clean;
use std::cell::Cell;
use std::io::{self, IsTerminal, Stdout, StdoutLock, Write};

thread_local! {
    /// Set while `Drawn` writes: what it brings is neosian's own drawing.
    static DRAWN: Cell<bool> = const { Cell::new(false) };
}

/// Lines that `look` drew: its colours reach the terminal. Each text in them was
/// cleaned when the line was made.
pub struct Drawn<W: Write>(pub W);

impl<W: Write> Write for Drawn<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let before = DRAWN.replace(true);
        let written = self.0.write(bytes);
        DRAWN.set(before);
        written
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

pub struct Screen<W: Write> {
    out: W,
    terminal: bool,
    /// A line that has not ended yet: a sequence can come in two writes.
    line: Vec<u8>,
}

impl Screen<StdoutLock<'static>> {
    pub fn of(stdout: &Stdout) -> Self {
        Self::new(stdout.lock(), stdout.is_terminal())
    }
}

impl<W: Write> Screen<W> {
    fn new(out: W, terminal: bool) -> Self {
        Self {
            out,
            terminal,
            line: Vec::new(),
        }
    }

    fn emit(&mut self) -> io::Result<()> {
        let line = std::mem::take(&mut self.line);
        // A sequence without an end may take the rest of its line, not the line's end.
        let (line, end) = match line.strip_suffix(b"\n") {
            Some(line) => (line, "\n"),
            None => (line.as_slice(), ""),
        };
        // Cleaned by its fields: a tab may be part of a table.
        for (n, field) in String::from_utf8_lossy(line).split('\t').enumerate() {
            if n > 0 {
                self.out.write_all(b"\t")?;
            }
            self.out
                .write_all(clean(field, usize::MAX, false).as_bytes())?;
        }
        self.out.write_all(end.as_bytes())
    }
}

impl<W: Write> Write for Screen<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if !self.terminal {
            return self.out.write(bytes);
        }
        if DRAWN.get() {
            self.emit()?;
            return self.out.write(bytes);
        }
        for part in bytes.split_inclusive(|byte| *byte == b'\n') {
            self.line.extend_from_slice(part);
            if part.ends_with(b"\n") {
                self.emit()?;
            }
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.emit()?;
        self.out.flush()
    }
}

impl<W: Write> Drop for Screen<W> {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(terminal: bool, writes: &[&[u8]]) -> String {
        let mut out = Vec::new();
        let mut screen = Screen::new(&mut out, terminal);
        for bytes in writes {
            screen.write_all(bytes).unwrap();
        }
        drop(screen);
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn a_drawn_line_keeps_its_colour_and_what_follows_is_cleaned_again() {
        let mut out = Vec::new();
        let mut screen = Screen::new(&mut out, true);
        screen.write_all(b"open ").unwrap();
        Drawn(&mut screen)
            .write_all(b"\x1b[1mbold\x1b[0m\n")
            .unwrap();
        screen.write_all(b"\x1b[1mstored\x1b[0m\n").unwrap();
        drop(screen);
        assert_eq!(out, b"open \x1b[1mbold\x1b[0m\nstored\n");
    }

    #[test]
    fn a_terminal_gets_the_text_and_nothing_that_steers_it() {
        let stored: &[&[u8]] = &[
            b"a \x1b[31mred\x1b[0m word\r\n",
            b"\x1b]0;a title\x07| one\t| two\n",
            // In two writes, and one that never ends takes only its own line along.
            b"split \x1b[3",
            b"1mhere\nopen \x1b]8;;",
            b"\nnext\x08\n",
            "caf\u{e9} \u{202e}reversed \u{1f469}".as_bytes(),
        ];
        assert_eq!(
            shown(true, stored),
            "a red word\n| one\t| two\nsplit here\nopen \nnext\ncaf\u{e9} reversed \u{1f469}"
        );
        let whole: Vec<u8> = stored.concat();
        assert_eq!(
            shown(false, stored).as_bytes(),
            whole,
            "a pipe gets every byte"
        );
    }
}
