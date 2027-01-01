//! What Vibe and Antigravity look like, and no more of it than neosian needs to type. Each
//! pattern was read from real screens, which are the tests. A screen of a newer version
//! that fits none of them is `Foot::Unknown`, and gets nothing.

use super::screen::{Dialog, Picture, after};

/// A program that is directed through its own terminal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Vibe,
    Agy,
}

/// What the lowest part of the screen is.
#[derive(Clone, Debug, PartialEq)]
pub enum Foot {
    /// The program's own field, and what is in it.
    Field {
        text: String,
        /// It does something.
        works: bool,
        /// Escape stops that, by its own words.
        stops: bool,
    },
    /// Its own question whether a tool may run.
    Asks(Dialog),
    /// Nothing that neosian knows, so nothing is typed.
    Unknown,
}

/// What a question is about, as the program's hook told it.
#[derive(Clone, Debug, PartialEq)]
pub enum About {
    Command(String),
    File(String),
    Other,
}

/// Rows under the field: the folder, the model, the keys.
const UNDER: usize = 2;
/// So much of a long text shows that the program has it in its field.
const ENOUGH: usize = 20;

impl Kind {
    pub fn foot(self, picture: &Picture) -> Foot {
        match self {
            Self::Vibe => vibe(picture),
            Self::Agy => agy(picture),
        }
        .unwrap_or(Foot::Unknown)
    }

    /// The key that allows once what `dialog` asks, if it asks about `about` and about
    /// nothing else. `why` is what the agent says it is for.
    pub fn yes(self, dialog: &Dialog, about: &About, why: &str) -> Option<char> {
        let rows = &dialog.about[..];
        let (words, same) = match self {
            Self::Vibe => ("Allow once", vibe_shows(dialog, about, why)),
            Self::Agy => ("Yes, run command", agy_shows(rows, about)),
        };
        // Both have it first, and the longer grants after it.
        dialog.key(words).filter(|key| same && *key == '1')
    }

    /// The key that refuses it: both have it last.
    pub fn no(self, dialog: &Dialog) -> Option<char> {
        let words = match self {
            Self::Vibe => "Deny",
            Self::Agy => "No",
        };
        let last = dialog.options.last()?.0;
        dialog.key(words).filter(|key| *key == last)
    }

    /// Whether the field shows `wanted`, which was pasted into it while it was empty.
    pub fn holds(self, field: &str, wanted: &str) -> bool {
        if field.trim().is_empty() {
            return false;
        }
        // Signs and smileys may be drawn in other ways than they were sent.
        let bare = |text: &str| -> String {
            let letters = text.chars().filter(|one| one.is_alphanumeric());
            letters.collect()
        };
        let (shown, whole) = (bare(field), bare(wanted));
        // Of a text that is higher than the field only a part is to be seen.
        if shown == whole || (shown.chars().count() >= ENOUGH && whole.contains(&shown)) {
            return true;
        }
        let Some(said) = field.trim().strip_prefix("[Pasted ") else {
            return false;
        };
        let Some(said) = said.strip_suffix(']') else {
            return false;
        };
        let count = |said: Option<&str>| said.and_then(|one| one.trim().parse::<usize>().ok());
        let letters = |one: usize| {
            let ways = [
                wanted.chars().count(),
                wanted.len(),
                wanted.encode_utf16().count(),
            ];
            ways.contains(&one)
        };
        match self {
            Self::Vibe => count(said.strip_suffix(" characters")).is_some_and(letters),
            Self::Agy => {
                let said = said
                    .strip_prefix("text #")
                    .and_then(|one| one.split_once(' '));
                let Some((_, said)) = said else { return false };
                let lines = said
                    .strip_prefix('+')
                    .and_then(|one| one.strip_suffix(" lines"));
                count(said.strip_suffix(" chars")).is_some_and(letters)
                    || count(lines).is_some_and(|one| {
                        let lines = wanted.lines().count();
                        one == lines || one + 1 == lines
                    })
            }
        }
    }
}

/// Vibe's own words between its question and the options. Everything else there comes from
/// the agent.
const RUNS: &str = "Allow Vibe to run this command?";
const OUTSIDE: [&str; 3] = [
    "This command accesses files outside the workspace.",
    "Outside workspace: ",
    "Outside workspace (one-time approval only)",
];

/// Whether the whole of Vibe's question is about this, row by row.
fn vibe_shows(dialog: &Dialog, about: &About, why: &str) -> bool {
    let Some((first, rows)) = dialog.about.split_first() else {
        return false;
    };
    match about {
        About::Command(command) if first == RUNS => {
            let rows = after(rows, why).unwrap_or(rows);
            let Some(rows) = after(rows, command) else {
                return false;
            };
            // What a longer grant would be for stands there only if one is offered.
            let grants = dialog.options.len() > 2;
            rows.iter().all(|row| {
                let outside = OUTSIDE.iter().any(|words| row.starts_with(words));
                outside || (grants && (row.ends_with('*') || row.ends_with("*`")))
            })
        }
        About::File(path) if first.starts_with("Permission for the ") => {
            // The first row that names one. What is to be written stands under it.
            let once = rows.first().is_some_and(|row| row == OUTSIDE[2]);
            let rows = &rows[usize::from(once)..];
            let named = |sign: &str| after(rows, &format!("{sign}{path}")).is_some();
            let shown = rows.first().and_then(|row| row.strip_prefix("File: "));
            named("Resolved path: ") || named("File: ") || shown.is_some_and(|one| ends(path, one))
        }
        _ => false,
    }
}

/// Whether the whole of Antigravity's question is about this.
fn agy_shows(rows: &[String], about: &About) -> bool {
    let About::Command(command) = about else {
        return false;
    };
    let [first, rows @ .., last] = rows else {
        return false;
    };
    let asks = first == "Requesting permission for:" && last == "Run this command?";
    asks && after(rows, command).is_some_and(<[_]>::is_empty)
}

/// Whether `shown` is the path, or its end from one folder on.
fn ends(path: &str, shown: &str) -> bool {
    let rest = path.strip_suffix(shown);
    path == shown || (!shown.contains("..") && rest.is_some_and(|rest| rest.ends_with('/')))
}

fn vibe(picture: &Picture) -> Option<Foot> {
    if let Some(rows) = picture.framed(1) {
        let keys = rows.iter().rev().find(|row| !row.trim().is_empty())?;
        // Its questions about tools end like this. What else it frames is not one.
        let asks = keys.trim().ends_with("Esc reject");
        return asks.then(|| Dialog::read(&rows))?.map(Foot::Asks);
    }
    let field = picture.field(1)?;
    let text = match field.sign {
        '>' => field.text,
        // The field says by its sign that what is in it is a command of Vibe.
        '/' => format!("/{}", field.text),
        _ => return None,
    };
    // A turning sign, what it does, and the keys if the window is wide enough.
    let turns = |one: char| ('\u{2800}'..='\u{28ff}').contains(&one);
    let works = field.above.starts_with(turns) && field.above.contains('…');
    let keys = ["Esc to interrupt", "Esc/Ctrl+C to interrupt"];
    let stops = works && keys.iter().any(|words| field.above.contains(words));
    Some(Foot::Field { text, works, stops })
}

/// What agy left running has a part of its own under the field: `● [16:29:32] sleep 60`.
const LEFT: &str = "● [";

fn agy(picture: &Picture) -> Option<Foot> {
    let bare = picture.without(LEFT);
    let picture = bare.as_ref().unwrap_or(picture);
    let works = picture.last().starts_with("esc to cancel");
    if let Some(field) = picture.field(UNDER) {
        let menu = picture.last().contains("↑/↓ navigate");
        if field.sign != '>' || menu {
            return None;
        }
        // Without text it may say there how it works: its own words, not the person's.
        let own = field.text.ends_with("(shift+tab to cycle)");
        let text = if own { String::new() } else { field.text };
        return Some(Foot::Field {
            text,
            works,
            stops: works,
        });
    }
    let rows = picture.under_rule(1)?;
    let keys = rows.iter().rev().find(|row| !row.trim().is_empty())?;
    let asks = works && keys.trim().starts_with("↑/↓ navigate");
    asks.then(|| Dialog::read(&rows))?.map(Foot::Asks)
}

#[cfg(test)]
#[path = "looks_tests.rs"]
mod tests;
