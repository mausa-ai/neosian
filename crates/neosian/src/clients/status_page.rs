//! `neosian status` on one screen: who is signed in, what each agent is connected to,
//! whether recording arrives, and the commands that repair what does not work. Files,
//! IDs and the last session are behind `--verbose` (`status_render`).

use super::agent_state::State;
use super::{diagnostics, recording, selection};
use crate::look::{Mark, View, page};
use crate::version;
use serde_json::Value;
use std::io::{self, Write};
use std::path::Path;

/// The column of the first rows' names.
const NAMES: usize = 10;

pub fn render(status: &Value, home: &Path, out: &mut impl Write) -> io::Result<()> {
    let mut view = page(out);
    view.step(&format!("neosian {}", version::VERSION))?;
    view.gap()?;
    let more = place(status, &mut view)?;
    view.step("Agents")?;
    agents(status, &selection::unticked(home), &mut view)?;
    if let Some(report) = status.get("recording") {
        view.step("Recording")?;
        recorded(report, &mut view)?;
    }
    let notes = diagnostics::copies(&status["installation"]);
    if !notes.is_empty() {
        view.step("Also")?;
        for note in notes {
            view.mark(Mark::Warn, &note)?;
        }
    }
    let left_out: String = match more {
        0 => "Files and IDs".into(),
        1 => "Files, IDs and the other project".into(),
        more => format!("Files, IDs and the {more} projects"),
    };
    view.foot(&format!("{left_out}: neosian status --verbose"))
}

/// Account, machine, workspace. Returns how many further projects can be read here.
fn place<W: Write>(status: &Value, view: &mut View<W>) -> io::Result<usize> {
    let text = |value: &Value| value.as_str().map(str::to_owned);
    if let Some(login) = status.get("login") {
        let name = text(&login["name"]).unwrap_or_else(|| "a host".into());
        let account = match text(&login["account"]["email"]) {
            Some(email) => format!("{name}, {email}"),
            None => name,
        };
        view.pair("Account", NAMES, &account)?;
        if let Some(machine) = text(&login["device"]["name"]).or(text(&login["token_name"])) {
            view.pair("Machine", NAMES, &machine)?;
        }
        if login["connected"] != true {
            view.mark(Mark::Fail, "This machine is no longer signed in.")?;
            view.command(6, "neosian login")?;
        } else if login["expires_soon"] == true {
            view.mark(Mark::Warn, "This machine's sign-in ends soon.")?;
            view.command(6, "neosian login")?;
        }
    } else if status.get("profile").is_none() {
        let home = status["home"].as_str().unwrap_or("-");
        view.pair("Storage", NAMES, &format!("this computer, in {home}"))?;
    }
    if let Some(profile) = status.get("profile") {
        let recording = match profile["capture"].as_str() {
            Some("shared") => "recording shared",
            Some("local") => "recording on this computer",
            _ => "recording off",
        };
        let name = profile["profile"].as_str().unwrap_or("-");
        view.pair("Workspace", NAMES, &format!("{name}, {recording}"))?;
        if let Some(issue) = profile["issue"].as_str() {
            view.mark(Mark::Fail, issue)?;
        } else if profile["ready"] != true {
            view.mark(Mark::Fail, "This workspace is not ready.")?;
            view.command(6, "neosian doctor")?;
        }
    }
    if let Some(error) = status["config_error"].as_str() {
        let path = status["config_path"].as_str().unwrap_or("-");
        view.mark(Mark::Fail, &format!("{path} is {error}"))?;
    }
    if let Some(error) = status["scopes_error"].as_str() {
        view.mark(Mark::Fail, &format!("The memory cannot be read: {error}"))?;
    }
    let own = ["/me", "/user", "/project"];
    let more = status["scopes"].as_object().map_or(0, |scopes| {
        scopes.keys().filter(|p| !own.contains(&p.as_str())).count()
    });
    if more > 0 {
        view.pair("Projects", NAMES, &format!("{more} more can be read here"))?;
    }
    Ok(more)
}

fn agents<W: Write>(status: &Value, left: &[String], view: &mut View<W>) -> io::Result<()> {
    let rows = status["clients"].as_array().map_or(&[][..], Vec::as_slice);
    let rows: Vec<_> = rows.iter().filter(|row| row["installed"] == true).collect();
    if rows.is_empty() {
        view.say("No agent was found on this computer.")?;
        return view.command(2, "neosian setup --client NAME --write");
    }
    let pad = rows
        .iter()
        .filter_map(|row| row["label"].as_str())
        .map(str::len)
        .max();
    let pad = pad.unwrap_or_default();
    for row in rows {
        let state = State::of(row);
        if selection::declined(left, row) {
            view.outcome(Mark::Off, state.label, pad, "you left it out")?;
            continue;
        }
        let mark = match (state.problems.is_empty(), state.connected.is_empty()) {
            (true, _) => Mark::Ok,
            (false, false) => Mark::Warn,
            (false, true) => Mark::Fail,
        };
        view.outcome(mark, state.label, pad, &state.summary())?;
        let mut said = "";
        for problem in &state.problems {
            for line in &problem.advice {
                view.quiet(6, line)?;
            }
            if problem.advice.is_empty() && said != problem.fix {
                view.command(6, &problem.fix)?;
                said = &problem.fix;
            }
        }
    }
    Ok(())
}

fn recorded<W: Write>(report: &Value, view: &mut View<W>) -> io::Result<()> {
    let lines = recording::lines(report);
    let several = lines.iter().filter(|line| line.host.is_some()).count() > 1;
    for line in lines {
        let mark = match line.state.as_str() {
            "blocked" | "failing" => Mark::Fail,
            "waiting" | "unserved" | "loose" | "dropped" => Mark::Warn,
            _ => Mark::Ok,
        };
        let text = match line.host {
            Some(host) if several => format!("{host}: {}", line.text),
            _ => line.text,
        };
        view.mark(mark, &text)?;
        for more in line.below {
            view.quiet(6, &more)?;
        }
    }
    Ok(())
}
