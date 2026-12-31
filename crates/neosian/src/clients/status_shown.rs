//! `neosian status` where frames and a table can be drawn: who is signed in, what each
//! agent has, and below that only what needs something.

use super::{
    agent_state::{Problem, State},
    context::Context,
    diagnostics, recording, remote_install, selection,
};
use crate::look::{Mark, Panel, Tone, View};
use serde_json::Value;
use std::io::{self, Write};
use std::path::Path;

pub fn render(status: &Value, home: &Path, view: &mut View<impl Write>) -> io::Result<()> {
    view.head(crate::version::VERSION, &crate::update::standing(home))?;
    let switch = crate::control::switch::read(home);
    let remote = switch.map(|switch| switch.on);
    view.panel(&about(status, home, remote))?;
    view.gap()?;
    for trouble in super::status_page::troubles(status) {
        view.mark(trouble.mark, &trouble.text)?;
        if let Some(fix) = trouble.fix {
            view.command(4, fix)?;
        }
    }
    agents(
        status,
        &selection::unticked(home),
        remote == Some(true),
        view,
    )?;
    if let Some(report) = status.get("recording") {
        view.gap()?;
        for line in recording::lines(report) {
            let several = line.host.filter(|_| report["destinations"][1].is_object());
            let text = several.map_or(line.text.clone(), |host| format!("{host}: {}", line.text));
            view.row(
                super::status_page::recorded_mark(&line.state),
                "Recording",
                &text,
                "",
            )?;
            for more in line.below {
                view.quiet(21, &more)?;
            }
        }
    }
    for note in diagnostics::copies(&status["installation"]) {
        view.mark(Mark::Warn, &note)?;
    }
    view.foot("Files and IDs: neosian status --verbose")
}

fn about(status: &Value, home: &Path, remote: Option<bool>) -> Panel {
    let mut panel = Panel::new(Tone::Quiet, "");
    let login = &status["login"];
    if login.is_object() {
        let host = login["name"].as_str().unwrap_or("a host");
        panel = match login["account"]["email"].as_str() {
            Some(email) => panel.pair("Account", email, host),
            None => panel.pair("Account", host, ""),
        };
        let machine = login["device"]["name"].as_str();
        if let Some(machine) = machine.or(login["token_name"].as_str()) {
            panel = panel.pair("Computer", machine, "");
        }
    } else if status.get("profile").is_none() {
        panel = panel.pair("Storage", "this computer", &home.to_string_lossy());
    }
    let more = match super::status_page::others(status) {
        0 => String::new(),
        more => format!("{more} more can be read here"),
    };
    if let Some(name) = status["profile"]["profile"].as_str() {
        panel = panel.pair("Memory", name, &more);
        let recording = match status["profile"]["capture"].as_str() {
            Some("shared") => "on",
            Some("local") => "on this computer only",
            _ => "off",
        };
        panel = panel.pair("Recording", recording, "");
    }
    match remote {
        Some(on) => panel.pair("Remote", if on { "on" } else { "off" }, ""),
        None => panel,
    }
}

/// The four things an agent can have, in the order of the table.
fn marks(row: &Value, state: &State, remote: Option<bool>) -> Vec<Mark> {
    let chats_only = row["registrations"]["mcp"]["storage"]["kind"] == "chats";
    let has = |part: &str| state.connected.contains(&part);
    let part = |there: bool, wanted: bool| match (there, wanted) {
        (true, _) => Mark::Ok,
        (false, true) => Mark::Warn,
        (false, false) => Mark::Off,
    };
    let hooks = row["hooks_present"] == true;
    let mut marks = vec![
        part(has("memory"), !chats_only),
        part(has("recording"), !chats_only && !hooks),
        part(has("messages") || has("message notices"), chats_only),
    ];
    if let Some(on) = remote {
        marks.push(part(on, false));
    }
    marks
}

/// What is wrong with the agents, and each command that repairs it once.
fn needs<W: Write>(states: &[(&Value, State)], view: &mut View<W>) -> io::Result<()> {
    let all = states.iter().flat_map(|(_, state)| {
        let label = state.label;
        state.problems.iter().map(move |problem| (label, problem))
    });
    let mut left: Vec<_> = all.collect();
    while let Some((_, first)) = left.first().copied() {
        let same = |(_, one): &(&str, &Problem)| one.fix == first.fix && one.advice.is_empty();
        let (now, later): (Vec<_>, Vec<_>) = if first.advice.is_empty() {
            left.into_iter().partition(same)
        } else {
            let mut left = left.into_iter();
            (left.by_ref().take(1).collect(), left.collect())
        };
        for (label, problem) in &now {
            view.mark(Mark::Warn, &format!("{label}: {}", problem.text))?;
            for line in &problem.advice {
                view.quiet(4, line)?;
            }
        }
        if first.advice.is_empty() {
            view.command(4, &first.fix)?;
        }
        left = later;
    }
    Ok(())
}

fn agents<W: Write>(
    status: &Value,
    left: &[String],
    remote: bool,
    view: &mut View<W>,
) -> io::Result<()> {
    let rows = status["clients"].as_array().map_or(&[][..], Vec::as_slice);
    let rows = rows.iter().filter(|row| row["installed"] == true);
    let (out, rows): (Vec<_>, Vec<_>) = rows.partition(|row| selection::declined(left, row));
    if rows.is_empty() && out.is_empty() {
        view.mark(Mark::Warn, "No agent was found on this computer.")?;
        return view.command(4, "neosian setup --client NAME --write");
    }
    let context = remote.then(Context::new).transpose()?;
    let mut heads = vec!["Agent", "Memory", "Recording", "Messages"];
    heads.extend(remote.then_some("Remote"));
    let states: Vec<_> = rows.iter().map(|row| (*row, State::of(row))).collect();
    let table: Vec<_> = states
        .iter()
        .map(|(row, state)| {
            let client = row["client"].as_str().unwrap_or("-");
            let on = context
                .as_ref()
                .map(|context| remote_install::status(client, context)["enabled"] == true);
            (state.label.to_owned(), marks(row, state, on))
        })
        .collect();
    if !table.is_empty() && !view.table(&heads, &table)? {
        // Without the table, what needs something is said once, below.
        for (_, state) in states.iter().filter(|(_, one)| one.problems.is_empty()) {
            view.mark(Mark::Ok, &format!("{}: {}", state.label, state.summary()))?;
        }
    }
    view.gap()?;
    needs(&states, view)?;
    if !out.is_empty() {
        let names = out.iter().filter_map(|row| row["label"].as_str());
        let names: Vec<_> = names.collect();
        view.hint(2, &format!("You left out: {}", names.join(", ")))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::{Style, read};
    use serde_json::json;

    fn said(row: &Value, remote: Option<bool>) -> String {
        let marks = marks(row, &State::of(row), remote);
        let sign = |mark: &Mark| match mark {
            Mark::Ok => '+',
            Mark::Warn => '!',
            Mark::Fail => 'x',
            Mark::Off => '-',
        };
        marks.iter().map(sign).collect()
    }

    #[test]
    fn the_table_warns_only_of_what_should_be_there() {
        let mut row = json!({"client": "cursor", "label": "Cursor", "mcp_registered": true,
            "hooks_present": true, "chat": {"enabled": true}});
        assert_eq!(said(&row, Some(true)), "++++");
        assert_eq!(said(&row, Some(false)), "+++-");
        assert_eq!(said(&row, None), "+++");
        row["hooks_present"] = json!(false);
        assert_eq!(said(&row, None), "+!+");
        // Switched off is no fault.
        row["hooks_present"] = json!(true);
        row["registrations"] = json!({"hooks": {"storage": {"capture": "off"}}});
        assert_eq!(said(&row, None), "+-+");
        // An account with messages alone has no memory here.
        let chats = json!({"client": "cursor", "label": "Cursor", "mcp_registered": true,
            "hooks_present": false, "registrations": {"mcp": {"storage": {"kind": "chats"}}}});
        assert_eq!(said(&chats, None), "--+");
    }

    #[test]
    fn a_narrow_window_says_once_what_an_agent_needs() {
        let row = |client: &str, label: &str, hooks: bool| {
            json!({"client": client, "label": label, "installed": true,
                "mcp_registered": true, "hooks_present": hooks, "chat": {"enabled": true}})
        };
        let rows = [
            row("claude-code", "Claude Code", true),
            row("cursor", "Cursor", false),
        ];
        let mut out = Vec::new();
        let mut view = View::new(&mut out, Style::rich(45));
        agents(&json!({ "clients": rows }), &[], false, &mut view).unwrap();
        let text = read(&String::from_utf8(out).unwrap());
        assert!(text.contains("Claude Code: memory"), "{text}");
        assert_eq!(text.matches("Cursor").count(), 1, "{text}");
    }
}
