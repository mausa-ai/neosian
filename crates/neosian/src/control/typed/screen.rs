//! What stands on the screen of a program, as far as neosian has to know it: whether its
//! own field is there and what it holds, and whether one of its own dialogs is. What fits
//! neither is not known, and nothing is typed into it.

/// The screen as it stands, row by row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub rows: Vec<String>,
    /// The program takes a paste as one piece.
    pub pastes: bool,
}

/// A question of the program, in its own words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dialog {
    /// The rows above the options, as the screen breaks them.
    pub about: Vec<String>,
    /// The key of each option and its words.
    pub options: Vec<(char, String)>,
}

/// The program's own field: between the two lowest lines across the screen.
#[derive(Debug, PartialEq)]
pub struct Field<'a> {
    /// What it begins with.
    pub sign: char,
    pub text: String,
    /// The row above it that is not empty.
    pub above: &'a str,
}

const RULE: char = '─';
/// A line across the screen has at least this many of them at its beginning.
const ACROSS: usize = 10;

/// It begins at the edge: one in a text stands further in.
fn is_rule(row: &str) -> bool {
    row.chars().take_while(|one| *one == RULE).count() >= ACROSS
}

/// Whether a text could draw such a line, wherever the screen breaks it.
pub fn has_line(text: &str) -> bool {
    text.split(|one| one != RULE)
        .any(|line| line.chars().count() >= ACROSS)
}

/// The key and the words of a row such as `> 1. Allow once`.
fn option(row: &str) -> Option<(char, &str)> {
    let row = row.trim().trim_start_matches(['>', '❯', '›']).trim_start();
    let (key, words) = row.split_once(". ")?;
    let mut key = key.chars();
    let one = key.next().filter(char::is_ascii_digit)?;
    key.next().is_none().then(|| (one, words.trim()))
}

impl Picture {
    /// The rows that are not empty, from the lowest up, with their places.
    fn upward(&self) -> impl Iterator<Item = (usize, &str)> {
        let rows = self.rows.iter().enumerate().rev();
        rows.map(|(at, row)| (at, row.trim()))
            .filter(|(_, row)| !row.is_empty())
    }

    /// The lines across the screen from the lowest up, and how many rows stand under each.
    fn rules(&self) -> impl Iterator<Item = (usize, usize)> {
        let rows = self.upward().enumerate();
        rows.filter(|(_, (at, _))| is_rule(&self.rows[*at]))
            .map(|(under, (at, _))| (at, under))
    }

    /// The lowest row that is not empty.
    pub fn last(&self) -> &str {
        self.upward().next().map_or("", |(_, row)| row)
    }

    /// The field, if at most `below` rows stand under it.
    pub fn field(&self, below: usize) -> Option<Field<'_>> {
        let mut rules = self.rules();
        let ((end, under), (start, _)) = (rules.next()?, rules.next()?);
        if under > below {
            return None;
        }
        let mut rows = self.rows[start + 1..end].iter().map(|row| row.trim());
        let mut first = rows.next()?.chars();
        let sign = first.next()?;
        let rest = rows.map(|row| format!("\n{row}"));
        let above = self.rows[..start].iter().rev().map(|row| row.trim());
        Some(Field {
            sign,
            text: first.as_str().trim_start().to_owned() + &rest.collect::<String>(),
            above: above.into_iter().find(|row| !row.is_empty()).unwrap_or(""),
        })
    }

    /// The same without the part between the two lowest lines, if every row there begins
    /// with `sign`.
    pub fn without(&self, sign: &str) -> Option<Self> {
        let mut rules = self.rules();
        let ((end, _), (start, _)) = (rules.next()?, rules.next()?);
        let mut part = self.rows[start + 1..end].iter().map(|row| row.trim());
        if !part.clone().any(|row| !row.is_empty())
            || !part.all(|row| row.is_empty() || row.starts_with(sign))
        {
            return None;
        }
        let rows = [&self.rows[..=start], &self.rows[end + 1..]].concat();
        Some(Self {
            rows,
            pastes: self.pastes,
        })
    }

    /// The box at the foot of the screen, if at most `below` rows stand under it: its
    /// rows without the frame.
    pub fn framed(&self, below: usize) -> Option<Vec<&str>> {
        let (_, (end, _)) = self
            .upward()
            .enumerate()
            .take(below + 1)
            .find(|(_, (_, row))| row.starts_with('└'))?;
        let start = self.rows[..end]
            .iter()
            .rposition(|row| row.trim_start().starts_with('┌'))?;
        let rows = self.rows[start + 1..end].iter();
        rows.map(|row| row.trim().strip_prefix('│')?.strip_suffix('│'))
            .collect()
    }

    /// What stands between the lowest line across the screen and its last `below` rows.
    pub fn under_rule(&self, below: usize) -> Option<Vec<&str>> {
        let (end, _) = self.upward().nth(below.checked_sub(1)?)?;
        let start = self.rows[..end].iter().rposition(|row| is_rule(row))?;
        Some(
            self.rows[start + 1..end]
                .iter()
                .map(String::as_str)
                .collect(),
        )
    }
}

impl Dialog {
    /// Read from rows: what it is about, then options such as `1. Allow once`. What it is
    /// about can look like options too, so the lowest `1.` is where they begin.
    pub fn read(rows: &[&str]) -> Option<Self> {
        let first = rows
            .iter()
            .rposition(|row| option(row).is_some_and(|(key, _)| key == '1'))?;
        let options: Vec<_> = rows[first..]
            .iter()
            .filter_map(|row| option(row))
            .map(|(key, words)| (key, words.to_owned()))
            .collect();
        let counted = options.iter().zip('1'..).all(|((key, _), at)| *key == at);
        let about = rows[..first].iter().map(|row| row.trim());
        counted.then(|| Self {
            about: about
                .filter(|row| !row.is_empty())
                .map(str::to_owned)
                .collect(),
            options,
        })
    }

    /// The key of the one option whose words begin with `words`.
    pub fn key(&self, words: &str) -> Option<char> {
        let mut fits = self
            .options
            .iter()
            .filter(|(_, one)| one.starts_with(words));
        let found = fits.next()?;
        fits.next().is_none().then_some(found.0)
    }
}

/// The rows after those that are `text` as a whole. Where the screen breaks a row a space
/// may be lost; everywhere else each letter counts.
pub fn after<'a>(rows: &'a [String], text: &str) -> Option<&'a [String]> {
    let mut left = text.trim();
    let mut rows = rows.iter();
    while !left.is_empty() {
        left = left.strip_prefix(rows.next()?.as_str())?.trim_start();
    }
    // A question about nothing is none.
    (!text.trim().is_empty()).then_some(rows.as_slice())
}
