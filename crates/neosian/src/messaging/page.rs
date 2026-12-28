//! `neosian messages list` and `view` for a person: what is due, what comes later and
//! the notes, each with a name short enough to type. `--json` has every field.

use super::handle::SHOWN;
use crate::clients::targets;
use crate::look::when::Clock;
use crate::look::{Mark, View, page};
use crate::memory::mounts::Mount;
use crate::store::time::Stamp;
use serde_json::Value;
use std::io::{self, Write};

/// How much of a message a list shows, in characters.
const CUT: usize = 160;
/// The column of the dates; `yesterday 09:00` is the widest.
const DATES: usize = 15;

/// What a list was asked for.
#[derive(Clone, Copy, Default)]
pub struct Asked<'a> {
    /// Which ones, where it was said.
    pub status: Option<&'a str>,
    pub text: Option<&'a str>,
}

pub struct Page<'a> {
    pub mounts: &'a [Mount],
    pub clock: Clock,
}

fn text<'a>(item: &'a Value, key: &str) -> &'a str {
    item[key].as_str().unwrap_or_default()
}

fn stamp(item: &Value, key: &str) -> Option<Stamp> {
    Stamp::parse(text(item, key)).ok()
}

/// `4c1f09ae.3`: the start of the ID, and which time it is.
fn handle(item: &Value) -> String {
    let id = text(item, "id");
    let short = id.get(..SHOWN).unwrap_or(id);
    format!("{short}.{}", item["occurrence"].as_i64().unwrap_or(1))
}

/// A note has no time of its own: it is due when it is written.
fn dated(item: &Value) -> bool {
    item["for"].is_string()
        || item["repeat"].is_object()
        || stamp(item, "due_at").map(Stamp::instant)
            != stamp(item, "created_at").map(Stamp::instant)
}

/// The body in one line, cut between words, and how much is left.
fn short(body: &str) -> String {
    let body = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = body.chars().count();
    if count <= CUT {
        return body;
    }
    let mut kept: String = body.chars().take(CUT).collect();
    if let Some(space) = kept.rfind(' ') {
        kept.truncate(space);
    }
    let left = count - kept.chars().count();
    format!("{kept} \u{2026} ({} more characters)", thousands(left))
}

fn thousands(number: usize) -> String {
    let digits = number.to_string();
    let mut said = String::new();
    for (n, digit) in digits.chars().enumerate() {
        if n > 0 && (digits.len() - n).is_multiple_of(3) {
            said.push(',');
        }
        said.push(digit);
    }
    said
}

/// Who wrote it: the agent's name, or how it came here.
fn writer(item: &Value) -> &str {
    let actor = text(item, "actor");
    if let Some(label) = actor.strip_prefix("mcp:").and_then(targets::label) {
        return label;
    }
    match actor.split(':').next() {
        Some("cli") => "the command line",
        Some("client") if actor.contains("import") => "an import",
        _ => actor,
    }
}

impl Page<'_> {
    /// `in website`; nothing for the person's own.
    fn place(&self, item: &Value) -> Option<String> {
        let mount = self.mounts.iter().find(|m| m.scope == text(item, "scope"));
        match mount.map(|mount| mount.path.as_str()) {
            Some("me" | "user") => None,
            Some("project") => Some("in this project".into()),
            Some(path) => Some(format!("in {path}")),
            None => Some(format!("in {}", text(item, "scope"))),
        }
    }

    /// `for you, every month, in website`.
    fn about(&self, item: &Value) -> String {
        let mut said = Vec::new();
        match text(item, "for") {
            "user" => said.push("for you".to_owned()),
            "agent" => said.push("for an agent".into()),
            _ => {}
        }
        match text(&item["repeat"], "every") {
            "daily" => said.push("every day".into()),
            "weekly" => said.push("every week".into()),
            "monthly" => said.push("every month".into()),
            _ if item["occurrence"].as_i64().is_some_and(|n| n > 1) => {
                said.push("put off before".into());
            }
            _ => {}
        }
        if let Some(missed) = item["repeat"]["missed"].as_i64().filter(|n| *n > 0) {
            said.push(format!("{missed} before it not done"));
        }
        said.extend(self.place(item));
        said.join(", ")
    }

    /// What stands under an entry: whom it is for and where it is, or who wrote it.
    fn beside(&self, item: &Value) -> String {
        let mut said = match text(item, "status") {
            "open" if dated(item) => return self.about(item),
            "open" => format!("from {}", writer(item)),
            other => other.to_owned(),
        };
        if let Some(place) = self.place(item) {
            said = format!("{said}, {place}");
        }
        said
    }

    /// `answer` is what `--json` gives.
    pub fn list(&self, answer: &Value, asked: Asked, out: &mut impl Write) -> io::Result<()> {
        let items = answer["items"].as_array().map_or(&[][..], Vec::as_slice);
        let mut view = page(out);
        let open = |item: &&Value| text(item, "status") == "open";
        let due = |item: &Value| stamp(item, "due_at").is_none_or(|at| self.clock.passed(at));
        let groups: [(&str, Vec<&Value>); 4] = [
            (
                "Due",
                items
                    .iter()
                    .filter(open)
                    .filter(|i| dated(i) && due(i))
                    .collect(),
            ),
            (
                "Later",
                items
                    .iter()
                    .filter(open)
                    .filter(|i| dated(i) && !due(i))
                    .collect(),
            ),
            (
                "Notes",
                items.iter().filter(open).filter(|i| !dated(i)).collect(),
            ),
            ("Finished", items.iter().filter(|i| !open(i)).collect()),
        ];
        for (group, items) in &groups {
            if items.is_empty() {
                continue;
            }
            view.step(group)?;
            for item in items {
                let key = if dated(item) { "due_at" } else { "created_at" };
                let when = stamp(item, key).map_or_else(|| "-".into(), |at| self.clock.say(at));
                view.entry(&when, *group == "Due", DATES, &short(text(item, "body")))?;
                view.about(DATES + 4, &self.beside(item), &handle(item))?;
            }
        }
        let first = groups.iter().find_map(|(_, items)| items.first().copied());
        if items.is_empty() {
            let none = match (asked.text, asked.status) {
                (Some(text), _) => format!("No message has \u{201c}{text}\u{201d} in it."),
                (None, Some("closed")) => "Nothing is finished yet.".into(),
                (None, Some("scheduled")) => "Nothing comes later.".into(),
                (None, Some("unread")) => "Nothing is unread.".into(),
                (None, Some("open")) => "Nothing is due, and there are no notes.".into(),
                (None, _) => "No reminders and no notes.".into(),
            };
            view.line(&none)?;
        }
        self.end(answer, first, asked, &mut view)
    }

    /// What is missing, what was cut, and the commands for more.
    fn end<W: Write>(
        &self,
        answer: &Value,
        first: Option<&Value>,
        asked: Asked,
        view: &mut View<W>,
    ) -> io::Result<()> {
        let missed = answer["missed"].as_array().map_or(&[][..], Vec::as_slice);
        if !missed.is_empty() {
            view.gap()?;
        }
        for missed in missed.iter().filter_map(Value::as_str) {
            view.mark(Mark::Warn, missed)?;
        }
        let finished = asked.status == Some("closed");
        if first.is_some() || !finished {
            view.gap()?;
        }
        if let Some(more) = cut(answer) {
            view.quiet(0, &format!("{more} All: neosian messages list --limit 500"))?;
        }
        if let Some(first) = first {
            view.quiet(
                0,
                &format!("Read one: neosian messages view {}", handle(first)),
            )?;
        }
        if !finished {
            view.quiet(0, "Finished ones: neosian messages list --status closed")?;
        }
        Ok(())
    }

    /// What a change did, in a sentence, and what follows from it.
    pub fn changed(&self, change: &str, item: &Value, out: &mut impl Write) -> io::Result<()> {
        const NAMES: usize = 5;
        let mut view = page(out);
        let kind = if dated(item) { "Reminder" } else { "Note" };
        let open = text(item, "status") == "open";
        let returns = change == "complete" && open;
        let done = match change {
            "send" => "is saved",
            "ack" => "is marked as read",
            "claim" | "renew" => "is yours to work on",
            "release" => "is free for another session",
            "complete" if open => "is done for this time and comes back",
            "complete" => "is done",
            "snooze" => "is put off",
            "cancel" if item["repeat"].is_object() => "is cancelled and does not come back",
            "cancel" => "is cancelled",
            _ => "is changed",
        };
        view.mark(Mark::Ok, &format!("{kind} {} {done}", handle(item)))?;
        let exact = |key: &str| stamp(item, key).map(|at| self.clock.exact(at));
        if let Some(due) = exact("due_at")
            .filter(|_| dated(item) && (returns || matches!(change, "send" | "snooze")))
        {
            view.pair("Due", NAMES, &due)?;
        }
        if change == "send" {
            view.pair("About", NAMES, &self.about(item))?;
        }
        if matches!(change, "claim" | "renew") {
            view.pair("Until", NAMES, &exact("claim_until").unwrap_or_default())?;
            view.pair("Token", NAMES, text(item, "claim_token"))?;
        }
        Ok(())
    }

    /// One message in full, its words set apart from neosian's.
    pub fn view(&self, item: &Value, out: &mut impl Write) -> io::Result<()> {
        const NAMES: usize = 7;
        let mut view = page(out);
        let kind = if dated(item) { "Reminder" } else { "Note" };
        view.step(&format!("{kind} {}", handle(item)))?;
        view.gap()?;
        let exact = |key: &str| stamp(item, key).map(|at| self.clock.exact(at));
        if let Some(due) = exact("due_at").filter(|_| dated(item)) {
            view.pair("Due", NAMES, &due)?;
        }
        let about = self.about(item);
        if !about.is_empty() {
            view.pair("About", NAMES, &about)?;
        }
        let at = exact("created_at").unwrap_or_default();
        view.pair("Written", NAMES, &format!("{at}, by {}", writer(item)))?;
        if text(item, "status") != "open" {
            view.pair("State", NAMES, text(item, "status"))?;
        }
        if let Some(outcome) = item["outcome"].as_str().filter(|text| !text.is_empty()) {
            view.pair("Result", NAMES, outcome)?;
        }
        view.gap()?;
        view.whole(text(item, "body"))?;
        view.foot(&format!(
            "Every field and its history: neosian messages view {} --json",
            handle(item)
        ))
    }
}

/// `50 of 62 are shown.`, where a list was cut.
pub fn cut(answer: &Value) -> Option<String> {
    let shown = answer["items"].as_array()?.len();
    let total = usize::try_from(answer["total"].as_u64()?).ok()?;
    (total > shown).then(|| format!("{shown} of {total} are shown."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::tz::TimeZone;
    use serde_json::json;

    fn item(id: &str, body: &str, due: &str, rest: Value) -> Value {
        let mut item = json!({"id": format!("{id}-0000-4000-8000-000000000000"), "body": body,
            "scope": "workspace:web", "actor": "mcp:codex", "status": "open", "occurrence": 1,
            "created_at": "2026-12-25T10:00:00Z", "due_at": due});
        for (key, value) in rest.as_object().unwrap() {
            item[key] = value.clone();
        }
        item
    }

    fn mounts() -> Vec<Mount> {
        let mount = |path: &str, scope: &str| Mount {
            scope: scope.into(),
            path: path.into(),
            read_only: false,
            edit_only: false,
            description: "",
        };
        vec![mount("me", "user:one"), mount("website", "workspace:web")]
    }

    fn told(draw: impl FnOnce(&Page, &mut Vec<u8>) -> io::Result<()>) -> String {
        let mounts = mounts();
        let now = Stamp::parse("2026-12-28T10:00:00Z").unwrap();
        let clock = Clock::at(now, TimeZone::UTC);
        let mut out = Vec::new();
        draw(
            &Page {
                mounts: &mounts,
                clock,
            },
            &mut out,
        )
        .unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn a_list_has_what_is_due_first_and_names_to_type() {
        let answer = json!({"total": 5, "missed": ["shop was not read: it is closed"], "items": [
            item("51c0be4d", "The server moved", "2026-12-25T10:00:00Z", json!({})),
            item("4c1f09ae", "Send the\n\u{1b}[2Jinvoices", "2026-12-28T09:00:00Z",
                json!({"for": "user", "scope": "user:one", "occurrence": 3,
                    "repeat": {"every": "monthly", "missed": 0}})),
            item("b7703d12", "Check issue #123", "2027-01-02T09:00:00Z", json!({"for": "agent"})),
        ]});
        assert_eq!(
            told(|page, out| page.list(&answer, Asked::default(), out)),
            "Due\n\
             \x20 today 09:00      Send the invoices\n\
             \x20                  for you, every month              4c1f09ae.3\n\
             \n\
             Later\n\
             \x20 Sat 2 Jan        Check issue #123\n\
             \x20                  for an agent, in website          b7703d12.1\n\
             \n\
             Notes\n\
             \x20 Fri 25 Dec       The server moved\n\
             \x20                  from Codex, in website            51c0be4d.1\n\
             \n\
             \x20 !   shop was not read: it is closed\n\
             \n\
             3 of 5 are shown. All: neosian messages list --limit 500\n\
             Read one: neosian messages view 4c1f09ae.3\n\
             Finished ones: neosian messages list --status closed\n"
        );
        let none = json!({"items": [], "total": 0});
        assert_eq!(
            told(|page, out| page.list(&none, Asked::default(), out)),
            "No reminders and no notes.\n\nFinished ones: neosian messages list --status closed\n"
        );
    }

    #[test]
    fn an_empty_list_says_what_was_looked_for() {
        let none = json!({"items": [], "total": 0});
        let finished = Asked {
            status: Some("closed"),
            ..Asked::default()
        };
        assert_eq!(
            told(|page, out| page.list(&none, finished, out)),
            "Nothing is finished yet.\n"
        );
        let words = Asked {
            status: Some("closed"),
            text: Some("rent"),
        };
        assert_eq!(
            told(|page, out| page.list(&none, words, out)),
            "No message has \u{201c}rent\u{201d} in it.\n"
        );
    }

    #[test]
    fn a_change_says_what_it_did_and_whether_it_comes_back() {
        let monthly = json!({"for": "user", "occurrence": 4, "repeat": {"every": "monthly"}});
        let item = |rest| item("4c1f09ae", "Rent", "2027-01-28T09:00:00Z", rest);
        assert_eq!(
            told(|page, out| page.changed("complete", &item(monthly.clone()), out)),
            "  ok  Reminder 4c1f09ae.4 is done for this time and comes back\n\
             \x20 Due    Thu 28 Jan, 09:00\n"
        );
        let mut closed = monthly;
        closed["status"] = "cancelled".into();
        assert_eq!(
            told(|page, out| page.changed("cancel", &item(closed), out)),
            "  ok  Reminder 4c1f09ae.4 is cancelled and does not come back\n"
        );
    }

    #[test]
    fn a_long_message_is_cut_and_says_how_much_is_left() {
        let body = "word ".repeat(400);
        let said = short(&body);
        assert!(
            said.ends_with("word \u{2026} (1,840 more characters)"),
            "{said}"
        );
        assert_eq!(short("a  b\nc"), "a b c");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }

    #[test]
    fn one_message_is_shown_whole_and_set_apart() {
        let item = item(
            "b7703d12",
            "One\n\nTwo \u{1b}[1mbold",
            "2027-01-02T09:00:00Z",
            json!({"for": "agent", "outcome": "not yet"}),
        );
        assert_eq!(
            told(|page, out| page.view(&item, out)),
            "Reminder b7703d12.1\n\
             \n\
             \x20 Due      Sat 2 Jan, 09:00\n\
             \x20 About    for an agent, in website\n\
             \x20 Written  Fri 25 Dec, 10:00, by Codex\n\
             \x20 Result   not yet\n\
             \n\
             \x20 | One\n\
             \x20 |\n\
             \x20 | Two bold\n\
             \n\
             Every field and its history: neosian messages view b7703d12.1 --json\n"
        );
    }
}
