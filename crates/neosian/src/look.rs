//! How a command reads on a person's terminal: named steps, indented lines with an
//! outcome mark, commands to copy, and prompts. Colour and bold only on a terminal
//! that allows them; never on a pipe, never for an agent, and never on text that
//! came from a host or from the store. A terminal can redraw one line during an upload.
use crate::login::terminal::{clean, wrap};
use std::io::{self, IsTerminal, Write};
use std::time::{Duration, Instant};

mod alarm;
mod ours;
mod page;
mod rich;
pub mod when;
pub use alarm::{Alarm, misread};
pub use page::{note, page, plain, trouble, warn};
pub use rich::{Panel, Tone, seen};

/// The width of output that is not a terminal, and of a terminal whose size is unknown.
const PLAIN_WIDTH: usize = 80;
/// The bounds of a terminal's width, so that lines stay readable.
const WIDTH: std::ops::RangeInclusive<usize> = 20..=100;
/// A line that is drawn again is left alone for this long.
const SOON: Duration = Duration::from_millis(125);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub color: bool,
    /// Frames, rows and signs: colour, the letters for them and room enough.
    pub rich: bool,
    live_progress: bool,
    pub width: usize,
}

impl Style {
    pub const PLAIN: Self = Self {
        color: false,
        rich: false,
        live_progress: false,
        width: PLAIN_WIDTH,
    };

    /// What stderr allows: colour on a terminal that has it unless `NO_COLOR` is
    /// set or `TERM` is `dumb`, and the terminal's width.
    pub fn stderr() -> Self {
        let tty = io::stderr().is_terminal();
        let columns = if tty {
            console::Term::stderr()
                .size_checked()
                .map(|(_, c)| usize::from(c))
        } else {
            None
        };
        let refused = Self::refused() || page::unwanted();
        Self::detect(tty, columns, refused || tty && !rich::able(true)).drawn(rich::letters())
    }

    /// Whether the environment asks for no colour.
    fn refused() -> bool {
        let set = |key: &str| std::env::var_os(key).filter(|v| !v.is_empty());
        set("NO_COLOR").is_some() || std::env::var_os("TERM").is_some_and(|t| t == "dumb")
    }

    fn detect(tty: bool, columns: Option<usize>, refuse_color: bool) -> Self {
        Self {
            color: tty && !refuse_color,
            rich: false,
            live_progress: tty && !refuse_color && columns.is_some_and(|c| c >= 20),
            // A terminal that reports no width (0 columns) is read as 80.
            width: match columns {
                Some(c) if tty && c > 0 => c.clamp(*WIDTH.start(), *WIDTH.end()),
                _ => PLAIN_WIDTH,
            },
        }
    }

    /// Rich where the terminal has the letters for it.
    fn drawn(self, letters: bool) -> Self {
        let rich = self.color && letters && self.width >= rich::NARROW;
        Self { rich, ..self }
    }

    fn paint(self, code: &str, text: &str) -> String {
        if self.color {
            format!("\u{1b}[{code}m{text}\u{1b}[0m")
        } else {
            text.to_owned()
        }
    }
}

#[derive(Clone, Copy)]
pub enum Mark {
    Ok,
    Warn,
    Fail,
    /// Switched off or left out, which is no fault.
    Off,
}

impl Mark {
    fn text(self, rich: bool) -> (&'static str, &'static str) {
        match self {
            Self::Ok if rich => ("✓", "32"),
            Self::Ok => ("ok", "32"),
            Self::Warn => ("!", "33"),
            Self::Fail if rich => ("✗", "31"),
            Self::Fail => ("x", "31"),
            Self::Off if rich => ("–", "2"),
            Self::Off => ("off", "2"),
        }
    }

    /// The sign with the room after it, and how wide both are.
    fn lead(self, style: Style) -> (String, usize) {
        let (word, code) = self.text(style.rich);
        let room = if style.rich { 2 } else { 4 };
        let gap = " ".repeat(room - crate::login::terminal::width(word));
        (format!("  {}{gap}", style.paint(code, word)), room + 2)
    }
}

pub struct View<W: Write> {
    out: W,
    style: Style,
    step: Option<String>,
    written: bool,
    progress_drawn: Option<Instant>,
    /// How often the line of `under_way` was drawn.
    turns: usize,
    /// When the person had done their part.
    since: Option<Instant>,
    /// The line above is empty.
    spaced: bool,
}

impl<W: Write> View<W> {
    pub fn new(out: W, style: Style) -> Self {
        Self {
            out,
            style,
            step: None,
            written: false,
            progress_drawn: None,
            turns: 0,
            since: None,
            spaced: false,
        }
    }

    /// Where the next output goes: the line that showed what goes on is gone by then.
    fn put(&mut self) -> io::Result<&mut W> {
        if self.style.rich && self.progress_drawn.take().is_some() {
            write!(self.out, "\r\u{1b}[K")?;
        }
        self.spaced = false;
        Ok(&mut self.out)
    }

    /// Redraw a single transfer line and flush it. A pipe or tiny terminal
    /// uses the caller's periodic plain-text progress instead.
    pub fn transfer_progress(&mut self, done: usize, total: usize) -> io::Result<bool> {
        if !self.style.live_progress || total == 0 {
            return Ok(false);
        }
        if self.style.rich {
            let soon = self
                .progress_drawn
                .is_some_and(|last| last.elapsed() < SOON);
            return if done < total && soon {
                Ok(true)
            } else {
                self.under_way("Memory", "", Some((done, total)))
            };
        }
        let digits = total.to_string().len();
        // Leave the last column free so a full frame never wraps.
        let cells = self.style.width.saturating_sub(12 + 2 * digits).min(20);
        if cells < 4 {
            return Ok(false);
        }
        if done < total
            && self
                .progress_drawn
                .is_some_and(|last| last.elapsed() < SOON)
        {
            return Ok(true);
        }
        let filled = done * cells / total;
        let percent = done * 100 / total;
        write!(
            self.out,
            "\r  [{}{}] {done:>digits$}/{total} {percent:>3}%",
            "#".repeat(filled),
            "-".repeat(cells - filled),
        )?;
        self.progress_drawn = Some(Instant::now());
        self.out.flush()?;
        Ok(true)
    }

    pub fn finish_progress(&mut self) -> io::Result<()> {
        if self.style.rich {
            return self.put()?.flush();
        }
        if self.progress_drawn.take().is_some() {
            writeln!(self.out)?;
            self.out.flush()?;
        }
        Ok(())
    }

    /// A step's heading, after a blank line; the same step continues.
    pub fn step(&mut self, title: &str) -> io::Result<()> {
        if self.step.as_deref() == Some(title) {
            return Ok(());
        }
        self.gap()?;
        let title_line = clean(title, 4096, false);
        let shown = self.style.paint("1", &title_line);
        writeln!(self.put()?, "{shown}")?;
        self.step = Some(title.to_owned());
        self.written = true;
        Ok(())
    }

    /// A line outside every step.
    pub fn line(&mut self, text: &str) -> io::Result<()> {
        self.lines("", 0, text)
    }

    /// A sentence in the current step.
    pub fn say(&mut self, text: &str) -> io::Result<()> {
        self.ours("  ", 2, text, "")
    }

    /// An outcome: `ok`, `!`, `x` or `off`, then the text.
    pub fn mark(&mut self, mark: Mark, text: &str) -> io::Result<()> {
        let (lead, indent) = mark.lead(self.style);
        self.lines(&lead, indent, text)
    }

    /// A failure: in the current step, or alone when no step has started.
    pub fn fail(&mut self, text: &str) -> io::Result<()> {
        let text = clean(text, 4096, false);
        if self.style.rich {
            return self.panel(&alarm::failed(&text));
        }
        if self.step.is_some() {
            self.mark(Mark::Fail, &text)
        } else {
            self.line(&text)
        }
    }

    /// A label in a column of `pad` characters, then the text.
    pub fn pair(&mut self, label: &str, pad: usize, text: &str) -> io::Result<()> {
        let shown = format!("{label:<pad$}");
        let shown = if self.style.rich {
            self.style.paint("2", &shown)
        } else {
            shown
        };
        self.lines(&format!("  {shown}  "), pad + 4, text)
    }

    /// Numbered actions.
    pub fn list(&mut self, items: &[String]) -> io::Result<()> {
        for (n, item) in items.iter().enumerate() {
            let lead = format!("  {}. ", n + 1);
            let indent = lead.len();
            self.ours(&lead, indent, item, "")?;
        }
        Ok(())
    }

    /// A host's text, cleaned, wrapped and set apart by a bar; never styled.
    pub fn quote(&mut self, text: &str) -> io::Result<()> {
        let text = clean(text, 8192, true);
        for paragraph in text.lines() {
            for line in wrap(paragraph, self.room(4)) {
                let bar = self.bar();
                writeln!(self.put()?, "  {bar} {line}")?;
            }
        }
        self.written = true;
        Ok(())
    }

    /// A writer that indents every line into the current step and cleans it.
    pub fn nested(&mut self) -> Nested<'_, W> {
        self.written = true;
        // A line that cannot be taken back only stays a moment longer.
        let _ = self.put();
        Nested {
            out: &mut self.out,
            line: Vec::new(),
            fresh: true,
        }
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }

    fn room(&self, indent: usize) -> usize {
        self.style.width.saturating_sub(indent).max(10)
    }

    /// What stands in front of a text that is not neosian's own.
    fn bar(&self) -> String {
        if self.style.rich {
            self.style.paint("2", "│")
        } else {
            "|".into()
        }
    }

    fn lines(&mut self, lead: &str, indent: usize, text: &str) -> io::Result<()> {
        self.draw(lead, indent, &clean(text, usize::MAX, true), "")
    }

    /// A sentence of neosian's own: where the output is rich its commands stand out.
    fn ours(&mut self, lead: &str, indent: usize, text: &str, base: &str) -> io::Result<()> {
        let text = if self.style.rich {
            ours::sentence(text)
        } else {
            clean(text, usize::MAX, true)
        };
        self.draw(lead, indent, &text, base)
    }

    fn draw(&mut self, lead: &str, indent: usize, text: &str, base: &str) -> io::Result<()> {
        let (pad, style, mut open) = (" ".repeat(indent), self.style, None);
        for (n, line) in wrap(text, self.room(indent)).iter().enumerate() {
            let line = ours::painted(line, style, &mut open, base);
            writeln!(self.put()?, "{}{line}", if n == 0 { lead } else { &pad })?;
        }
        self.written = true;
        Ok(())
    }
}

/// Lines written through it appear two columns in, cleaned of escape
/// sequences and control characters; a flushed partial line (a prompt)
/// is shown at once.
pub struct Nested<'a, W: Write> {
    out: &'a mut W,
    line: Vec<u8>,
    fresh: bool,
}

impl<W: Write> Nested<'_, W> {
    fn emit(&mut self, end: bool) -> io::Result<()> {
        let text = clean(&String::from_utf8_lossy(&self.line), usize::MAX, false);
        self.line.clear();
        if self.fresh && !(text.is_empty() && end) {
            write!(self.out, "  ")?;
        }
        write!(self.out, "{text}")?;
        self.fresh = end;
        if end {
            writeln!(self.out)?;
        }
        Ok(())
    }
}

impl<W: Write> Write for Nested<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        for byte in buf {
            if *byte == b'\n' {
                self.emit(true)?;
            } else {
                self.line.push(*byte);
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.line.is_empty() {
            self.emit(false)?;
        }
        self.out.flush()
    }
}

impl<W: Write> Drop for Nested<'_, W> {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

#[cfg(test)]
impl Style {
    /// A person's terminal of this width.
    pub const fn rich(width: usize) -> Self {
        Self {
            color: true,
            rich: true,
            live_progress: true,
            width,
        }
    }
}

#[cfg(test)]
/// Every sequence away, as a person reads it.
pub fn read(text: &str) -> String {
    text.lines()
        .map(|line| {
            let shown = line.rsplit("\r\u{1b}[K").next().unwrap_or_default();
            clean(shown, usize::MAX, false).trim_end().to_owned() + "\n"
        })
        .collect()
}

#[cfg(test)]
mod tests;
