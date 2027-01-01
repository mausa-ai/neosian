//! The calls that have not come back, and which of them a dialog on the screen is about.

use std::path::Path;

use serde_json::Value;

use crate::control::session::Ask;
use crate::control::typed::looks::{About, Kind};
use crate::control::typed::news;
use crate::control::typed::screen::{Dialog, has_line};

/// A call of a tool that has not come back.
pub struct Call {
    pub id: String,
    pub ask: Ask,
    about: About,
    /// Every text in it.
    texts: Vec<String>,
}

/// What the page is asked, by what the dialog is known, and the call, if one fits.
pub type Found = (Ask, About, Option<String>);

fn texts(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::String(text) => found.push(text.clone()),
        Value::Array(all) => all.iter().for_each(|one| texts(one, found)),
        Value::Object(all) => all.values().for_each(|one| texts(one, found)),
        _ => {}
    }
}

/// Without what the screen may draw in another way: signs, spaces, breaks.
fn bare(text: &str) -> String {
    text.chars().filter(|one| one.is_alphanumeric()).collect()
}

impl Call {
    pub fn new(id: String, name: &str, input: &Value, folder: &Path) -> Self {
        let (ask, about) = news::question(name, input, folder);
        let mut all = vec![format!("{}{}", ask.why, ask.detail)];
        texts(input, &mut all);
        Self {
            id,
            ask,
            about,
            texts: all,
        }
    }

    /// Whether a dialog that shows `other` could be the one of this call: it begins the
    /// same, or what it holds moves on the screen, where neosian cannot follow, or is a line
    /// that may look like the one above a dialog.
    fn may_look_like(&self, other: &Self) -> bool {
        let moves = |one: char| one.is_control() && !matches!(one, '\n' | '\t');
        let begins = match &other.about {
            About::Command(command) => Some(bare(command)),
            _ => None,
        };
        self.texts.iter().any(|text| {
            text.contains(moves)
                || has_line(text)
                || begins
                    .as_ref()
                    .is_some_and(|begins| bare(text).starts_with(begins))
        })
    }
}

/// What a dialog is about: the one call that it shows, or else what stands in it, which
/// may only be refused.
pub fn about(calls: &[Call], kind: Kind, dialog: &Dialog) -> Found {
    let fits = |call: &&Call| kind.yes(dialog, &call.about, &call.ask.why).is_some();
    if let Some(first) = calls.iter().find(fits) {
        // If it could be another one too, nobody can say which it is.
        let part = calls.iter().any(|other| {
            other.id != first.id
                && other.ask != first.ask
                && (fits(&other) || other.may_look_like(first))
        });
        let about = if part {
            About::Other
        } else {
            first.about.clone()
        };
        let ask = Ask {
            part,
            ..first.ask.clone()
        };
        return (ask, about, Some(first.id.clone()));
    }
    let ask = Ask {
        tool: "Question".into(),
        detail: dialog.about.join("\n"),
        part: true,
        ..Ask::default()
    };
    (ask, About::Other, None)
}
