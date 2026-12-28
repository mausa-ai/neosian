//! The terminal checklist: arrows and Space where the cursor can move, typed
//! numbers elsewhere. Only Enter by itself connects. An agent left unticked stays
//! unticked at the next setup.

use crate::look::{Style, page};
use crate::store::fileio::{atomic_write, private_mkdir};
use console::{Key, Term};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

const KEYS: &str = "  Arrows move, Space ticks, Enter connects, q cancels.";

/// One agent of the list: its name, what is connected, and whether that needs a repair.
pub struct Row {
    pub label: &'static str,
    pub state: String,
    pub wrong: bool,
}

struct List<'a> {
    offered: &'a [Row],
    ticked: Vec<bool>,
    at: usize,
}

#[derive(Debug, PartialEq)]
enum Pressed {
    More,
    Enter,
    Cancel,
}

impl List<'_> {
    fn press(&mut self, key: &Key) -> Pressed {
        let count = self.offered.len();
        match key {
            Key::ArrowUp => self.at = (self.at + count - 1) % count,
            Key::ArrowDown => self.at = (self.at + 1) % count,
            Key::Char(' ') => self.ticked[self.at] = !self.ticked[self.at],
            Key::Char(digit @ '1'..='9') => {
                let index = *digit as usize - '1' as usize;
                if index < count {
                    self.at = index;
                    self.ticked[index] = !self.ticked[index];
                }
            }
            Key::Enter => return Pressed::Enter,
            // The last one is Ctrl-D, the end of the input.
            Key::Escape | Key::CtrlC | Key::Char('q' | 'Q' | '\u{4}') => return Pressed::Cancel,
            _ => {}
        }
        Pressed::More
    }

    fn row(&self, index: usize, style: Style, here: bool) -> String {
        let row = &self.offered[index];
        let tick = if self.ticked[index] { "x" } else { " " };
        let widest = self.offered.iter().map(|row| row.label.len()).max();
        let pad = widest.unwrap_or(0);
        let name = format!("[{tick}] {:<pad$}", row.label);
        let name = if here { style.name(&name) } else { name };
        let state = if row.wrong {
            style.late(&row.state)
        } else {
            style.quiet(&row.state)
        };
        format!("{name}   {state}")
    }

    fn rows(&self, asking: bool, style: Style) -> Vec<String> {
        let mut rows: Vec<String> = (0..self.offered.len())
            .map(|index| {
                let here = asking && index == self.at;
                let mark = if here { style.name(">") } else { " ".into() };
                format!("  {mark} {}", self.row(index, style, here))
            })
            .collect();
        rows.extend(asking.then(|| style.quiet(KEYS)));
        rows
    }

    fn picked(self) -> Vec<usize> {
        let ticked = self.ticked.into_iter().enumerate();
        ticked.filter_map(|(i, yes)| yes.then_some(i)).collect()
    }
}

/// Draw the list and follow the keys; None where the person cancels.
fn keys(
    mut list: List,
    style: Style,
    mut read: impl FnMut() -> io::Result<Key>,
    mut draw: impl FnMut(&[String]) -> io::Result<()>,
) -> io::Result<Option<Vec<usize>>> {
    loop {
        draw(&list.rows(true, style))?;
        match list.press(&read()?) {
            Pressed::More => {}
            Pressed::Enter => {
                draw(&list.rows(false, style))?;
                return Ok(Some(list.picked()));
            }
            Pressed::Cancel => return Ok(None),
        }
    }
}

/// Whether single keys can be read and drawn lines replaced. On Windows a shell
/// that sets TERM (Git Bash, Cygwin) may not have a console to read keys from.
fn movable() -> bool {
    match std::env::var("TERM") {
        Ok(term) => cfg!(not(windows)) && !term.is_empty() && term != "dumb",
        Err(_) => cfg!(windows),
    }
}

fn select(
    offered: &[Row],
    ticked: Vec<bool>,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> io::Result<Option<Vec<usize>>> {
    let mut list = List {
        offered,
        ticked,
        at: 0,
    };
    loop {
        for index in 0..offered.len() {
            let row = list.row(index, Style::PLAIN, false);
            writeln!(out, "  {}. {row}", index + 1)?;
        }
        write!(out, "Numbers toggle; Enter confirms; q cancels: ")?;
        out.flush()?;
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 || line.trim().eq_ignore_ascii_case("q") {
            return Ok(None);
        }
        // A space is someone ticking a box, not someone who is done.
        if line.trim_end_matches(['\r', '\n']).is_empty() {
            return Ok(Some(list.picked()));
        }
        let numbers: Result<Vec<_>, _> = line
            .replace(',', " ")
            .split_whitespace()
            .map(str::parse::<usize>)
            .collect();
        match numbers {
            Ok(mut numbers)
                if !numbers.is_empty()
                    && numbers.iter().all(|i| (1..=offered.len()).contains(i)) =>
            {
                numbers.sort_unstable();
                numbers.dedup();
                for i in numbers {
                    list.ticked[i - 1] = !list.ticked[i - 1];
                }
            }
            _ => writeln!(out, "Enter numbers from the list.")?,
        }
    }
}

/// The clients to connect, as the person ticks them; None where they cancel.
pub fn choose(
    home: &Path,
    clients: &[String],
    offered: &[Row],
    out: &mut impl Write,
) -> io::Result<Option<Vec<String>>> {
    let left = unticked(home);
    let ticked: Vec<bool> = clients.iter().map(|c| !left.contains(c)).collect();
    page(&mut *out).step("Connect your agents")?;
    writeln!(out)?;
    out.flush()?;
    let answer = if movable() {
        let list = List {
            offered,
            ticked: ticked.clone(),
            at: 0,
        };
        let (term, mut drawn) = (Term::stdout(), 0);
        let width = usize::from(term.size().1).saturating_sub(1).max(20);
        keys(
            list,
            Style::stdout(),
            || term.read_key_raw(),
            |rows| {
                term.clear_last_lines(drawn)?;
                drawn = rows.len();
                rows.iter()
                    .try_for_each(|row| term.write_line(&console::truncate_str(row, width, "")))
            },
        )
    } else {
        Err(io::ErrorKind::Unsupported.into())
    };
    let picked = match answer {
        Ok(picked) => picked,
        // No keys here after all: the numbers ask again.
        Err(_) => select(offered, ticked, &mut io::stdin().lock(), out)?,
    };
    Ok(picked.map(|picked| picked.into_iter().map(|i| clients[i].clone()).collect()))
}

fn file(home: &Path) -> PathBuf {
    home.join("setup-unticked")
}

/// The clients a person left unticked, one name a line.
pub fn unticked(home: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(file(home)).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

/// An agent that was left unticked in setup, and that nothing has connected since.
pub fn declined(left: &[String], row: &serde_json::Value) -> bool {
    let nothing = row["mcp_registered"] != true && row["hooks_present"] != true;
    nothing && left.iter().any(|client| row["client"] == client.as_str())
}

/// Keep what was left unticked of the `offered`; what is connected, by whichever
/// way, is ticked again.
pub fn remember(home: &Path, offered: &[String], connected: &[String]) -> io::Result<()> {
    let before = unticked(home);
    let mut left = before.clone();
    left.extend(offered.iter().cloned());
    left.retain(|client| !connected.contains(client));
    left.sort_unstable();
    left.dedup();
    if left == before {
        return Ok(());
    }
    private_mkdir(home)?;
    let text: String = left.iter().map(|client| format!("{client}\n")).collect();
    atomic_write(&file(home), &text, true)
}

#[cfg(test)]
mod tests;
