//! A command's answer to a person on normal output: headings, rows, outcomes and the
//! commands that help. The words are the same everywhere; colour and the width of the
//! lines follow the terminal, and a pipe gets each sentence on one line.

use super::{Mark, Style, View};
use crate::login::terminal::{clean, width};
use crate::screen::Drawn;
use std::io::{self, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};

/// Where the handles of a list stand, counted from its texts.
const HANDLES: usize = 32;

static PLAIN: AtomicBool = AtomicBool::new(false);

/// `--plain`: no colour in this run, whatever the terminal allows.
pub fn plain() {
    PLAIN.store(true, Ordering::Relaxed);
}

fn set(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| !value.is_empty())
}

/// Whether `--plain`, `NEOSIAN_PLAIN` or an agent that reads this speaks against colour.
pub(super) fn unwanted() -> bool {
    PLAIN.load(Ordering::Relaxed) || set("NEOSIAN_PLAIN") || crate::clients::agent::asks()
}

impl Style {
    /// What normal output allows. An agent that holds a terminal gets no colour, and a
    /// pipe no line breaks inside a sentence, so that a search in it finds whole lines.
    pub fn stdout() -> Self {
        let tty = io::stdout().is_terminal();
        let columns = tty
            .then(|| console::Term::stdout().size_checked())
            .flatten();
        let refused = Self::refused() || unwanted();
        let style = Self::detect(
            tty,
            columns.map(|(_, c)| usize::from(c)),
            refused || tty && !super::rich::able(false),
        );
        let style = style.drawn(super::rich::letters());
        if tty {
            style
        } else {
            Self {
                width: usize::MAX,
                ..style
            }
        }
    }
}

impl Style {
    /// A name to act on: a command, a path, the line the cursor stands on.
    pub fn name(self, text: &str) -> String {
        self.paint(if self.rich { "94" } else { "36" }, text)
    }

    /// Something of less weight.
    pub fn quiet(self, text: &str) -> String {
        self.paint("2", text)
    }

    /// Something that waits for the person.
    pub fn late(self, text: &str) -> String {
        self.paint("33", text)
    }
}

/// A page on `out`, in the style that normal output allows.
pub fn page<W: Write>(out: W) -> View<Drawn<W>> {
    View::new(Drawn(out), Style::stdout())
}

/// A sentence that says how something went: with its mark for a person, and alone in its
/// line for everybody else.
pub fn note(out: &mut impl Write, mark: Mark, text: &str) -> io::Result<()> {
    let mut view = page(&mut *out);
    if view.rich() {
        return view.mark(mark, text);
    }
    writeln!(out, "{text}")
}

/// The same on stderr, for something to know.
pub fn warn(err: &mut impl Write, text: &str) -> io::Result<()> {
    let style = Style::stderr();
    if style.rich {
        return View::new(err, style).mark(Mark::Warn, text);
    }
    writeln!(err, "{text}")
}

/// The same on stderr, for what did not work.
pub fn trouble(err: &mut impl Write, text: &str) -> io::Result<()> {
    let style = Style::stderr();
    if style.rich {
        return View::new(err, style).fail(text);
    }
    writeln!(err, "{text}")
}

impl<W: Write> View<W> {
    /// A blank line, but not at the top.
    pub fn gap(&mut self) -> io::Result<()> {
        if self.written && !(self.spaced && self.style.rich) {
            writeln!(self.put()?)?;
            self.spaced = true;
        }
        Ok(())
    }

    /// An outcome with a name in a column of `pad` characters.
    pub fn outcome(&mut self, mark: Mark, name: &str, pad: usize, text: &str) -> io::Result<()> {
        let name = clean(name, usize::MAX, false);
        let (sign, indent) = mark.lead(self.style);
        let gap = " ".repeat(pad.saturating_sub(width(&name)));
        self.lines(
            &format!("{sign}{name}{gap}  "),
            pad.max(width(&name)) + indent + 2,
            text,
        )
    }

    /// An entry of a list: when or who in a column of `pad` characters, then the text.
    /// `late` stands out.
    pub fn entry(&mut self, lead: &str, late: bool, pad: usize, text: &str) -> io::Result<()> {
        let lead = clean(lead, usize::MAX, false);
        let room = " ".repeat(pad.saturating_sub(width(&lead)));
        let shown = if late {
            self.style.late(&lead)
        } else {
            lead.clone()
        };
        self.lines(
            &format!("  {shown}{room}  "),
            pad.max(width(&lead)) + 4,
            text,
        )
    }

    /// A stored text in full, set apart by a bar in front of each of its lines, so that
    /// none of it reads as neosian's own.
    pub fn whole(&mut self, text: &str) -> io::Result<()> {
        for paragraph in clean(text, usize::MAX, true).lines() {
            for line in super::wrap(paragraph, self.room(4)) {
                let bar = self.bar();
                writeln!(self.put()?, "{}", format!("  {bar} {line}").trim_end())?;
            }
        }
        self.written = true;
        Ok(())
    }

    /// What belongs to an entry, of less weight, with its handle in a column.
    pub fn about(&mut self, indent: usize, text: &str, handle: &str) -> io::Result<()> {
        let text = clean(text, usize::MAX, false);
        let gap = " ".repeat(HANDLES.saturating_sub(width(&text)));
        let line = self.style.quiet(&format!("{text}{gap}  {handle}"));
        self.written = true;
        writeln!(self.put()?, "{}{line}", " ".repeat(indent))
    }

    /// A command to copy, on a line of its own that is never broken.
    pub fn command(&mut self, indent: usize, text: &str) -> io::Result<()> {
        let text = clean(text, usize::MAX, false);
        let shown = self.style.name(&text);
        self.written = true;
        writeln!(self.put()?, "{}{shown}", " ".repeat(indent))
    }

    /// A name to copy, such as a document's path, with something of less weight after it.
    pub fn found(&mut self, name: &str, aside: &str) -> io::Result<()> {
        self.gap()?;
        let (name, aside) = (
            clean(name, usize::MAX, false),
            clean(aside, usize::MAX, false),
        );
        self.written = true;
        let (name, aside) = (self.style.name(&name), self.style.quiet(&aside));
        writeln!(self.put()?, "{name}  {aside}")
    }

    /// A sentence in the current step in which `words` stand out.
    pub fn say_marking(&mut self, text: &str, words: &[String]) -> io::Result<()> {
        for line in super::wrap(&clean(text, usize::MAX, true), self.room(2)) {
            let shown = self.marked(&line, words);
            writeln!(self.put()?, "  {shown}")?;
        }
        self.written = true;
        Ok(())
    }

    fn marked(&self, line: &str, words: &[String]) -> String {
        let low = line.to_lowercase();
        // Where lower case changes a text's length, its places are not the same.
        if !self.style.color || low.len() != line.len() {
            return line.to_owned();
        }
        let (mut shown, mut at) = (String::new(), 0);
        while let Some((start, end)) = words
            .iter()
            .filter(|word| !word.is_empty())
            .filter_map(|word| {
                low[at..]
                    .find(word.as_str())
                    .map(|n| (at + n, at + n + word.len()))
            })
            .min_by_key(|(start, end)| (*start, usize::MAX - end))
            .filter(|(start, end)| line.is_char_boundary(*start) && line.is_char_boundary(*end))
        {
            shown += &line[at..start];
            shown += &self.style.paint("1", &line[start..end]);
            at = end;
        }
        shown + &line[at..]
    }

    /// What to do about the line above, of less weight; its commands stand out.
    pub fn hint(&mut self, indent: usize, text: &str) -> io::Result<()> {
        let base = if self.style.color { "2" } else { "" };
        self.ours(&" ".repeat(indent), indent, text, base)
    }

    /// The last line: what was left out, and the command that shows it.
    pub fn foot(&mut self, text: &str) -> io::Result<()> {
        self.gap()?;
        self.hint(0, text)
    }

    /// Something of less weight.
    pub fn quiet(&mut self, indent: usize, text: &str) -> io::Result<()> {
        let pad = " ".repeat(indent);
        for line in super::wrap(&clean(text, usize::MAX, true), self.room(indent)) {
            let line = self.style.quiet(&line);
            writeln!(self.put()?, "{pad}{line}")?;
        }
        self.written = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_looked_for_stand_out_and_the_stored_text_keeps_its_letters() {
        let style = Style {
            color: true,
            width: 80,
            ..Style::PLAIN
        };
        let mut out = Vec::new();
        let mut view = View::new(&mut out, style);
        let words = ["postgres".to_owned(), "post".to_owned(), String::new()];
        view.say_marking("Postgres \u{1b}[31mand the poster", &words)
            .unwrap();
        view.say_marking("\u{130}stanbul postgres", &words).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "  \u{1b}[1mPostgres\u{1b}[0m and the \u{1b}[1mpost\u{1b}[0mer\n  \u{130}stanbul postgres\n"
        );
    }
}
