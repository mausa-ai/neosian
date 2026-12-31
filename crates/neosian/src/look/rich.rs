//! What a person's terminal gets beyond headings and marks: a head line, rows with a
//! name in front, framed panels, a line that shows how far something is, and tables.
//! Where the output is not rich (a pipe, an agent, no colour, no letters for it), the
//! same content comes as `look`'s plain lines, or the caller says it in its own.

use super::{Mark, Style, View, ours};
use crate::login::terminal::{clean, width, wrap};
use std::io::{self, IsTerminal, Write};
use std::time::{Duration, Instant};

/// The column of a row's name.
const NAMES: usize = 15;
/// The least and the most a frame takes.
pub(super) const NARROW: usize = 40;
const WIDE: usize = 78;
const TURNING: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// Whether this terminal's language settings have the letters that frames are made of.
pub(super) fn letters() -> bool {
    let set = ["LC_ALL", "LC_CTYPE", "LANG"]
        .into_iter()
        .filter_map(std::env::var_os)
        .find(|value| !value.is_empty());
    set.map_or(cfg!(any(windows, target_os = "macos")), |value| {
        let value = value.to_string_lossy().to_lowercase();
        cfg!(windows) || value.contains("utf-8") || value.contains("utf8")
    })
}

/// Whether the terminal understands colour. On Windows it is asked, which also turns it on.
pub(super) fn able(error: bool) -> bool {
    let term = if error {
        console::Term::stderr()
    } else {
        console::Term::stdout()
    };
    cfg!(unix) || term.features().colors_supported()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// It waits for the person.
    Asks,
    Good,
    Care,
    Wrong,
    Quiet,
}

impl Tone {
    fn code(self) -> &'static str {
        match self {
            Self::Asks => "94",
            Self::Good => "32",
            Self::Care => "33",
            Self::Wrong => "31",
            // Not bright black, which some palettes give the colour of the background.
            Self::Quiet => "2",
        }
    }
}

enum Part {
    Gap,
    Say(String),
    Point(String),
    Pair(String, String),
    Code(String),
    Theirs(String),
}

/// Lines in a frame, with a title.
pub struct Panel {
    tone: Tone,
    title: String,
    foot: String,
    parts: Vec<Part>,
}

impl Panel {
    pub fn new(tone: Tone, title: &str) -> Self {
        Self {
            tone,
            title: clean(title, 60, false),
            foot: String::new(),
            parts: Vec::new(),
        }
    }

    fn with(mut self, part: Part) -> Self {
        self.parts.push(part);
        self
    }

    /// Something short in the lower edge.
    pub fn foot(mut self, text: &str) -> Self {
        self.foot = clean(text, 40, false);
        self
    }

    pub fn gap(self) -> Self {
        self.with(Part::Gap)
    }

    /// A sentence of neosian's own; its commands and addresses stand out.
    pub fn say(self, text: &str) -> Self {
        self.with(Part::Say(ours::sentence(text)))
    }

    /// One of several.
    pub fn point(self, text: &str) -> Self {
        self.with(Part::Point(ours::sentence(text)))
    }

    pub fn pair(self, name: &str, text: &str, aside: &str) -> Self {
        let mut text = clean(text, usize::MAX, false);
        if !aside.is_empty() {
            text = format!("{text} {}", ours::aside(&format!("· {aside}")));
        }
        self.with(Part::Pair(clean(name, 40, false), text))
    }

    /// A code to compare.
    pub fn code(self, text: &str) -> Self {
        self.with(Part::Code(clean(text, 64, false)))
    }

    /// A host's own words, which get no colour.
    pub fn theirs(self, text: &str) -> Self {
        self.with(Part::Theirs(clean(text, 8192, true)))
    }

    /// Each line as the terminal gets it, and how wide it is.
    fn lines(&self, style: Style, room: usize) -> Vec<(String, usize)> {
        let mut lines = Vec::new();
        let mut add = |lead: &str, text: &str| {
            let (indent, mut open) = (width(&clean(lead, usize::MAX, false)), None);
            for (n, line) in wrap(text, room - indent).iter().enumerate() {
                let shown = ours::painted(line, style, &mut open, "");
                let lead = if n == 0 {
                    lead.to_owned()
                } else {
                    " ".repeat(indent)
                };
                lines.push((format!("{lead}{shown}"), indent + width(line)));
            }
        };
        let names = self.parts.iter().map(|part| match part {
            Part::Pair(name, _) => width(name) + 3,
            _ => 0,
        });
        let names = names.max().unwrap_or(0);
        for part in &self.parts {
            match part {
                Part::Gap => add("", ""),
                Part::Say(text) => add("", text),
                Part::Point(text) => add(&format!("{} ", style.paint("94", "•")), text),
                Part::Pair(name, text) => {
                    let gap = " ".repeat(names - width(name));
                    add(&format!("{}{gap}", style.paint("2", name)), text);
                }
                Part::Code(code) => add(&style.paint("1;30;104", &format!("  {code}  ")), ""),
                Part::Theirs(text) => text.lines().for_each(|line| add("", line)),
            }
        }
        lines
    }
}

impl<W: Write> View<W> {
    /// Whether frames, rows and tables are drawn here.
    pub fn rich(&self) -> bool {
        self.style.rich
    }

    /// The first line of a command: its name, and at the right something about it.
    pub fn head(&mut self, what: &str, aside: &str) -> io::Result<()> {
        if !self.style.rich {
            return Ok(());
        }
        let style = self.style;
        let (what, aside) = (clean(what, 40, false), clean(aside, 40, false));
        let used = "∩ neosian ".chars().count() + width(&what) + width(&aside);
        let gap = " ".repeat(self.span().saturating_sub(used).max(2));
        self.gap()?;
        let sign = style.paint("1;94", "∩");
        let name = style.paint("1", "neosian");
        let (what, aside) = (style.paint("2", &what), style.paint("2", &aside));
        let line = format!("{sign} {name} {what}{gap}{aside}");
        writeln!(self.put()?, "{}", line.trim_end())?;
        self.written = true;
        self.gap()
    }

    /// From here on it is neosian that takes the time.
    pub fn begin(&mut self) {
        self.since = Some(Instant::now());
    }

    pub fn took(&self) -> Option<Duration> {
        self.since.map(|since| since.elapsed())
    }

    fn span(&self) -> usize {
        self.style.width.min(WIDE)
    }

    /// An outcome with a name in front, and after it something of less weight.
    pub fn row(&mut self, mark: Mark, name: &str, text: &str, aside: &str) -> io::Result<()> {
        let (sign, code) = mark.text(self.style.rich);
        let name = clean(name, 40, false);
        let gap = " ".repeat((NAMES + 2).saturating_sub(width(&name)).max(2));
        let lead = format!("  {} {name}{gap}", self.style.paint(code, sign));
        let indent = 4 + width(&name) + gap.len();
        let mut text = clean(text, usize::MAX, false);
        if !aside.is_empty() {
            text = format!("{text} {}", ours::aside(&format!("· {aside}")));
        }
        self.draw(&lead, indent, text.trim_start(), "")
    }

    /// From one version to another.
    pub fn change(&mut self, from: &str, to: &str) -> io::Result<()> {
        let (from, to) = (clean(from, 40, false), clean(to, 40, false));
        let arrow = self.style.paint("2", "→");
        let to = self.style.paint("1;94", &to);
        writeln!(self.put()?, "  {from}  {arrow}  {to}")?;
        self.written = true;
        self.gap()
    }

    /// The same content in a frame, or as a step where there are none.
    pub fn panel(&mut self, panel: &Panel) -> io::Result<()> {
        if !self.style.rich {
            return self.unframed(panel);
        }
        let (style, whole) = (self.style, self.span());
        let edge = |text: &str| style.paint(panel.tone.code(), text);
        let line = |used: usize| "─".repeat(whole.saturating_sub(used));
        self.gap()?;
        let out = self.put()?;
        if panel.title.is_empty() {
            writeln!(out, "{}", edge(&format!("╭{}╮", line(2))))?;
        } else {
            let title = style.paint(&format!("1;{}", panel.tone.code()), &panel.title);
            let rest = line(5 + width(&panel.title));
            writeln!(out, "{} {title} {}", edge("╭─"), edge(&format!("{rest}╮")))?;
        }
        for (text, used) in panel.lines(style, whole - 6) {
            // A word that is too long, such as an address, stays whole: it can be copied.
            match (whole - 6).checked_sub(used) {
                Some(rest) => {
                    writeln!(
                        out,
                        "{}  {text}{}  {}",
                        edge("│"),
                        " ".repeat(rest),
                        edge("│")
                    )?;
                }
                None => writeln!(out, "{}  {text}", edge("│"))?,
            }
        }
        if panel.foot.is_empty() {
            writeln!(out, "{}", edge(&format!("╰{}╯", line(2))))?;
        } else {
            let foot = style.paint("2", &panel.foot);
            let rest = line(5 + width(&panel.foot));
            writeln!(out, "{} {foot} {}", edge(&format!("╰{rest}")), edge("─╯"))?;
        }
        self.written = true;
        self.step = None;
        Ok(())
    }

    fn unframed(&mut self, panel: &Panel) -> io::Result<()> {
        if !panel.title.is_empty() {
            self.step(&panel.title)?;
        }
        for part in &panel.parts {
            match part {
                Part::Gap => {}
                Part::Say(text) | Part::Point(text) | Part::Code(text) => self.say(text)?,
                Part::Pair(name, text) => self.pair(name, NAMES, text)?,
                Part::Theirs(text) => self.quote(text)?,
            }
        }
        Ok(())
    }

    /// The one line that shows what goes on, drawn again each time and gone with the next
    /// output. False where nothing can be drawn twice.
    pub fn under_way(
        &mut self,
        name: &str,
        now: &str,
        done: Option<(usize, usize)>,
    ) -> io::Result<bool> {
        if !self.style.rich || !self.style.live_progress {
            return Ok(false);
        }
        let style = self.style;
        self.turns = self.turns.wrapping_add(1);
        let sign = style.paint("94", TURNING[self.turns % TURNING.len()]);
        let (name, now) = (clean(name, 40, false), clean(now, 40, false));
        let gap = " ".repeat((NAMES + 2).saturating_sub(width(&name)).max(2));
        let lead = 4 + width(&name) + gap.len();
        let mut line = format!("  {sign} {name}{gap}");
        let mut room = self.span().saturating_sub(lead + 1);
        if let Some((done, total)) = done.filter(|(_, total)| *total > 0) {
            let said = format!("{done} of {total}");
            let cells = room.saturating_sub(said.len() + 16).min(26);
            if cells >= 6 {
                let full = done.min(total) * cells / total;
                line += &style.paint("94", &"━".repeat(full));
                line += &style.paint("2", &"━".repeat(cells - full));
                line += "  ";
                room = room.saturating_sub(cells + 2);
            }
            line += &format!("{said}  ");
            room = room.saturating_sub(said.len() + 2);
        }
        if width(&now) <= room {
            line += &style.paint("2", &now);
        }
        write!(self.out, "\r{}\u{1b}[K", line.trim_end())?;
        self.progress_drawn = Some(Instant::now());
        self.out.flush()?;
        Ok(true)
    }

    /// Names in the first column and one mark for each of the others. False where the
    /// terminal is too narrow for it.
    pub fn table(&mut self, heads: &[&str], rows: &[(String, Vec<Mark>)]) -> io::Result<bool> {
        let style = self.style;
        let [first, others @ ..] = heads else {
            return Ok(false);
        };
        let names = rows.iter().map(|(name, _)| width(name));
        let names = names.chain([width(first)]).max().unwrap_or(0) + 2;
        let least = others.iter().map(|head| width(head) + 2).max().unwrap_or(2);
        let cell = self.span().saturating_sub(names + 2) / others.len().max(1);
        if !style.rich || cell < least {
            return Ok(false);
        }
        let cell = cell.min(14);
        // The names take the room that is left, so that it is as wide as a frame.
        let names = self.span().saturating_sub(4 + cell * others.len());
        let centred = |text: &str, code: &str| {
            let left = (cell - width(text)) / 2;
            let right = cell - width(text) - left;
            let text = style.paint(code, text);
            format!("{}{text}{}", " ".repeat(left), " ".repeat(right))
        };
        let left = |text: &str, code: &str| {
            let gap = " ".repeat(names - width(text));
            format!("  {}{gap}", style.paint(code, text))
        };
        self.gap()?;
        let out = self.put()?;
        let head: String = others.iter().map(|head| centred(head, "2")).collect();
        writeln!(out, "{}{}", left(first, "2"), head.trim_end())?;
        let line = "─".repeat(names + cell * others.len());
        writeln!(out, "  {}", style.paint("2", &line))?;
        for (name, marks) in rows {
            let marks = marks.iter().map(|mark| mark.text(true));
            let marks: String = marks.map(|(sign, code)| centred(sign, code)).collect();
            let name = left(&clean(name, 40, false), "1");
            writeln!(out, "{name}{}", marks.trim_end())?;
        }
        self.written = true;
        Ok(true)
    }
}

/// Whether a person sees normal output in the rich form.
pub fn seen() -> bool {
    io::stdout().is_terminal() && Style::stdout().rich
}
