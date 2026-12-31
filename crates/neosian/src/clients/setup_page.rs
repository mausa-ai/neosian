//! What `neosian setup` tells a person: before it writes, one line for each agent with
//! what would change; after it wrote, how each agent ended and what is left to do.
//! Files, commands and settings are behind `--verbose` (`setup_text`).

use super::agent_state::State;
use super::context::Context;
use super::selection::{self, Row};
use super::setup_outcome::{Outcome, PARTS};
use super::{diagnostics, status, targets};
use crate::login::output::say;
use crate::login::steps::outcome_lines;
use crate::look::{Mark, View, page};
use serde_json::Value;
use std::io::{self, Write};
use std::path::Path;

pub fn render(outcome: &Outcome, out: &mut impl Write) -> io::Result<()> {
    let mut view = page(out);
    view.head("setup", "")?;
    if outcome.asked {
        // The list of agents stands above.
        view.line("")?;
    }
    if outcome.write {
        written(outcome, &mut view)?;
    } else {
        preview(outcome, &mut view)?;
    }
    for note in diagnostics::copies(&outcome.installation) {
        view.gap()?;
        view.mark(Mark::Warn, &note)?;
    }
    if outcome.write {
        view.foot("What is connected now: neosian status")
    } else {
        view.foot("Every file and command: neosian setup --verbose")
    }
}

/// The agents of the list, each with what is connected now.
pub fn offered(home: &Path, clients: &[String], context: &Context) -> Vec<Row> {
    let left = selection::unticked(home);
    let row = |client: &String| {
        let found = status::client_status(client, context);
        let state = State::of(&found);
        let new = state.connected.is_empty();
        Row {
            label: targets::label(client).unwrap_or("-"),
            state: match (new, state.problems.first()) {
                (true, _) if left.contains(client) => "you left it out".into(),
                (true, _) => "not connected yet".into(),
                (false, Some(problem)) => problem.text.clone(),
                (false, None) => "connected".into(),
            },
            wrong: !new && !state.problems.is_empty(),
        }
    };
    clients.iter().map(row).collect()
}

fn label(row: &Value) -> &str {
    row["label"].as_str().unwrap_or("-")
}

fn preview<W: Write>(outcome: &Outcome, view: &mut View<W>) -> io::Result<()> {
    view.step("What setup would do")?;
    view.gap()?;
    if let Some(error) = outcome.storage["error"].as_str() {
        view.mark(Mark::Fail, error)?;
        view.gap()?;
    }
    let pad = outcome.rows.iter().map(|row| label(row).len()).max();
    let pad = pad.unwrap_or_default();
    for (row, before) in outcome.rows.iter().zip(&outcome.before) {
        if outcome
            .left_out
            .iter()
            .any(|client| row["client"] == client.as_str())
        {
            view.pair(label(row), pad, "nothing, you left it out")?;
            continue;
        }
        let refused: Vec<&Value> = refusals(row).collect();
        if refused.is_empty() {
            view.pair(label(row), pad, &change(row, before))?;
            let asks = |part: &str| row[part]["trust_hint"].is_string();
            if row["client"] == "codex" && !told(before) && (asks("hooks") || asks("chat")) {
                view.quiet(pad + 4, &say("next_codex_hooks"))?;
            }
            for note in notes(row) {
                view.quiet(pad + 4, &note)?;
            }
        } else {
            view.pair(label(row), pad, "it cannot be connected as it is:")?;
            reasons(&refused, pad + 4, view)?;
        }
    }
    view.gap()?;
    view.line("Nothing is written yet. To choose and write:")?;
    view.command(2, "neosian setup --write")
}

/// Whether both hooks that Codex asks about are there already.
fn told(before: &Value) -> bool {
    before["hooks_present"] == true && before["chat"]["enabled"] == true
}

/// What setup found beside the registration, such as another file that wins over it.
fn notes(row: &Value) -> Vec<String> {
    let mut said: Vec<String> = Vec::new();
    said.extend(row["mcp"]["note"].as_str().map(str::to_owned));
    let shadow = row["mcp"]["mcp_shadowed_by"].as_str();
    if let Some(file) = shadow.filter(|_| row["client"] == "muse-code") {
        said.push(format!(
            "{file} stays, and Muse Code uses it instead of yours"
        ));
    }
    said
}

fn refusals(row: &Value) -> impl Iterator<Item = &Value> {
    let parts = PARTS.iter().map(|part| &row[*part]);
    parts.filter(|part| !part.is_null() && part["success"] != true)
}

/// Why, once each: memory and recording are often refused for one reason.
fn reasons<W: Write>(refused: &[&Value], indent: usize, view: &mut View<W>) -> io::Result<()> {
    let mut said = Vec::new();
    for part in refused {
        for text in [&part["error"], &part["hint"]] {
            if let Some(text) = text.as_str().filter(|text| !said.contains(text)) {
                view.quiet(indent, text)?;
                said.push(text);
            }
        }
    }
    Ok(())
}

/// `connect recording; update memory`, from what is there and what setup writes.
fn change(row: &Value, before: &Value) -> String {
    let there = State::of(before).connected;
    let chats_only = row["hooks"].is_null();
    let moved = |part: &str| {
        let registered = &before["registrations"][part];
        !registered.is_null() && registered["executable"]["matches_selected"] != true
    };
    let parts = [
        (
            if chats_only { "messages" } else { "memory" },
            true,
            moved("mcp"),
        ),
        (
            "recording",
            // Switched off in the workspace: the hooks are there and record nothing.
            !chats_only && before["registrations"]["hooks"]["storage"]["capture"] != "off",
            moved("hooks"),
        ),
        (
            "message notices",
            !row["chat"].is_null() && row["chat"]["disabled"] != true,
            false,
        ),
    ];
    let (mut new, mut old) = (vec![], vec![]);
    for (part, wanted, moved) in parts {
        if wanted && !there.contains(&part) {
            new.push(part);
        } else if wanted && moved {
            old.push(part);
        }
    }
    let mut said = vec![];
    if !new.is_empty() {
        said.push(format!("connect {}", new.join(", ")));
    }
    if !old.is_empty() {
        said.push(format!("start {} from this neosian", old.join(", ")));
    }
    if said.is_empty() {
        "nothing new, its files are written again".into()
    } else {
        said.join("; ")
    }
}

fn written<W: Write>(outcome: &Outcome, view: &mut View<W>) -> io::Result<()> {
    let mut next = Vec::new();
    view.step(&say("step_agents"))?;
    outcome_lines(outcome, view, &mut next, true)?;
    for row in &outcome.rows {
        let refused: Vec<&Value> = refusals(row).collect();
        if !refused.is_empty() {
            view.gap()?;
            view.say(&format!("{} was not connected because:", label(row)))?;
            reasons(&refused, 4, view)?;
        }
    }
    for row in &outcome.rows {
        for note in notes(row) {
            view.gap()?;
            view.mark(Mark::Warn, &format!("{}: {note}", label(row)))?;
        }
    }
    if !next.is_empty() {
        view.step(&say("step_next"))?;
        view.list(&next)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shown(rows: Vec<Value>, before: Vec<Value>, left_out: &[&str]) -> String {
        let outcome = Outcome {
            write: false,
            asked: false,
            level: "user".into(),
            rows,
            before,
            left_out: left_out.iter().map(ToString::to_string).collect(),
            searched: vec![],
            installation: Value::Null,
            storage: Value::Null,
            failed: false,
        };
        let mut out = Vec::new();
        render(&outcome, &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    fn before(client: &str, server: bool, hooks: bool, here: bool) -> Value {
        let part = json!({"executable": {"matches_selected": here}, "storage": {"ready": true}});
        json!({"client": client, "mcp_registered": server, "hooks_present": hooks,
            "registrations": {"mcp": if server { part.clone() } else { Value::Null },
                "hooks": if hooks { part } else { Value::Null }}})
    }

    #[test]
    fn the_preview_says_what_changes_for_each_agent() {
        let fine = json!({"success": true});
        let trust = json!({"success": true, "trust_hint": "open /hooks"});
        let refused =
            json!({"success": false, "error": "cannot read x\u{1b}[2J", "hint": "repair it"});
        let row = |client: &str, label: &str, mcp: &Value, hooks: &Value| json!({"client": client, "label": label, "mcp": mcp, "hooks": hooks});
        let text = shown(
            vec![
                row("codex", "Codex", &fine, &trust),
                row("cursor", "Cursor", &fine, &fine),
                row("pi", "Pi", &fine, &fine),
                row("vibe", "Vibe", &fine, &fine),
                row("agy", "Antigravity", &refused, &refused),
                row("opencode", "OpenCode", &fine, &Value::Null),
            ],
            vec![
                before("codex", true, false, true),
                before("cursor", false, false, true),
                before("pi", true, true, true),
                before("vibe", true, true, false),
                before("agy", false, false, true),
                before("opencode", false, false, true),
            ],
            &["cursor"],
        );
        assert_eq!(
            text,
            "What setup would do\n\
             \n\
             \x20 Codex        connect recording\n\
             \x20              In Codex, open /hooks and approve the new hook.\n\
             \x20 Cursor       nothing, you left it out\n\
             \x20 Pi           nothing new, its files are written again\n\
             \x20 Vibe         start memory, recording from this neosian\n\
             \x20 Antigravity  it cannot be connected as it is:\n\
             \x20              cannot read x\n\
             \x20              repair it\n\
             \x20 OpenCode     connect messages\n\
             \n\
             Nothing is written yet. To choose and write:\n\
             \x20 neosian setup --write\n\
             \n\
             Every file and command: neosian setup --verbose\n"
        );
    }
}
