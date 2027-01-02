//! A login as a person's terminal shows it where it can draw: the code to compare in a
//! frame, a row for each thing that is settled, and what is left at the end. Everywhere
//! else `steps` says the same in lines.
use super::{
    Login,
    output::{Mark, View, fill, host as shown, say},
    steps::{names, outcome_lines},
};
use crate::clients::{
    setup::{self, Setup},
    setup_outcome::{self, Outcome, Ran},
    setup_text,
};
use crate::look::{Panel, Tone};
use serde_json::Value;
use std::io::{self, Write};
use std::time::{Duration, Instant};

/// Where a row's text begins.
const TEXT: usize = 21;

/// The code, and the address for a browser that did not open. The address stays whole, so
/// that it can be copied.
pub fn approve(ui: &mut View<impl Write>, address: &str, code: &str) -> io::Result<()> {
    let panel = Panel::new(Tone::Asks, &say("rich_approve"));
    let panel = panel.say(&say("rich_approve_open")).gap().code(code);
    ui.panel(&panel)?;
    ui.quiet(3, &say("rich_approve_else"))?;
    ui.command(3, address)?;
    ui.gap()
}

/// Waits for `long`, and shows that it does.
pub fn wait(ui: &mut View<impl Write>, long: Duration) {
    let end = Instant::now() + long;
    let name = say("rich_signed_in");
    while ui
        .under_way(&name, &say("rich_waiting"), None)
        .unwrap_or(false)
    {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        std::thread::sleep(left.min(Duration::from_millis(100)));
    }
    std::thread::sleep(end.saturating_duration_since(Instant::now()));
}

pub fn connected(ui: &mut View<impl Write>, refresh: bool, email: &str) -> io::Result<()> {
    let aside = if refresh {
        say("rich_refreshed")
    } else {
        String::new()
    };
    ui.row(Mark::Ok, &say("rich_signed_in"), &shown(email), &aside)
}

/// The host's own words about recording.
pub fn notice(ui: &mut View<impl Write>, host: &str, text: &str) -> io::Result<()> {
    let title = fill("notice_from", &[("host", &shown(host))]);
    let title = title.trim_end_matches(':');
    ui.panel(&Panel::new(Tone::Quiet, title).theirs(text))?;
    ui.gap()
}

pub fn recording(ui: &mut View<impl Write>, off: bool) -> io::Result<()> {
    let (mark, text, aside) = if off {
        (Mark::Off, "rich_off", "rich_recording_off")
    } else {
        (Mark::Ok, "rich_on", "rich_recording_on")
    };
    ui.row(mark, &say("step_recording"), &say(text), &say(aside))
}

/// The rest of a login that succeeded; its exit code.
pub fn finish(
    args: &Login,
    doc: &Value,
    ui: &mut View<impl Write>,
    mut next: Vec<String>,
    connect: bool,
) -> io::Result<u8> {
    memory(doc, ui)?;
    messages(doc, ui)?;
    if let Some(readable) = super::steps::sealed(doc) {
        let (mark, aside) = match readable {
            true => (Mark::Ok, say("rich_encryption_coming")),
            false => (Mark::Warn, String::new()),
        };
        ui.row(
            mark,
            &say("step_encryption"),
            &say("rich_encryption"),
            &aside,
        )?;
        if !readable {
            ui.hint(TEXT, &say("encryption_waiting"))?;
        }
    }
    remote(&doc["remote"], ui)?;
    if let Some(on) = doc["updates"].as_bool() {
        let (text, aside) = if on {
            ("rich_updates_on", "rich_updates_on_aside")
        } else {
            ("rich_updates_off", "rich_updates_off_aside")
        };
        ui.row(Mark::Ok, &say("step_updates"), &say(text), &say(aside))?;
    }
    let mut code = 0;
    if args.refresh {
        if doc["updated"] == true {
            next.push(say("next_restart_refreshed"));
        }
    } else if connect {
        code = agents(ui, args.verbose, &mut next)?;
    } else {
        next.push(say("next_setup"));
    }
    if args.verbose {
        super::steps::details(doc, ui)?;
    }
    ready(doc, ui, &next, code)?;
    Ok(code)
}

fn memory(doc: &Value, ui: &mut View<impl Write>) -> io::Result<()> {
    let name = say("rich_memory");
    if doc["plan"] == "messages" {
        return ui.row(Mark::Ok, &name, &say("rich_memory_here"), "");
    }
    let here = doc["project"]["root"].as_str();
    let bound = here.and(doc["project"]["profile"].as_str());
    let workspace = bound.or(doc["default_profile"].as_str());
    let all = names(&doc["managed"]);
    if workspace.is_none() && all.is_empty() {
        return Ok(());
    }
    let aside = match (bound, all.len()) {
        (Some(_), _) => say("rich_memory_folder"),
        (None, 0 | 1) => String::new(),
        (None, more) => fill("rich_memory_more", &[("count", &(more - 1).to_string())]),
    };
    let count = all.len().to_string();
    let named = workspace.or(all.first().filter(|_| all.len() == 1).map(String::as_str));
    let text = named.map_or_else(|| fill("rich_memories", &[("count", &count)]), shown);
    let aside = named.map_or(String::new(), |_| aside);
    ui.row(Mark::Ok, &name, &text, &aside)?;
    let removed = names(&doc["removed"]);
    if !removed.is_empty() {
        let line = fill("workspaces_removed", &[("names", &removed.join(", "))]);
        ui.row(Mark::Warn, "", &line, "")?;
    }
    Ok(())
}

fn messages(doc: &Value, ui: &mut View<impl Write>) -> io::Result<()> {
    let name = say("step_messages");
    match doc["messages"].as_str() {
        None => Ok(()),
        Some("ready") => ui.row(Mark::Ok, &name, &say("rich_messages_ready"), ""),
        Some(standing) => {
            ui.row(Mark::Warn, &name, &say("rich_messages_not"), "")?;
            ui.hint(TEXT, &say(&format!("messages_{standing}")))
        }
    }
}

fn remote(found: &Value, ui: &mut View<impl Write>) -> io::Result<()> {
    if found.is_null() {
        return Ok(());
    }
    let name = say("step_remote");
    if let Some(why) = found["error"].as_str() {
        return ui.row(Mark::Warn, &name, &shown(why), "");
    }
    if found["on"] == true {
        ui.row(Mark::Ok, &name, &say("rich_on"), &say("rich_remote_on"))?;
    } else {
        ui.row(Mark::Off, &name, &say("rich_off"), &say("rich_remote_off"))?;
    }
    for client in names(&found["failed"]) {
        let label = crate::clients::targets::label(&client).unwrap_or(&client);
        ui.hint(TEXT, &fill("remote_failed", &[("label", label)]))?;
    }
    Ok(())
}

/// Connects every agent that is found here, and shows how far that is.
fn agents(ui: &mut View<impl Write>, verbose: bool, next: &mut Vec<String>) -> io::Result<u8> {
    let name = say("step_agents");
    let (mut said, mut notes) = (Vec::new(), Vec::new());
    let ran = setup::apply(&Setup::login(), &mut said, &mut notes, &mut |label, at| {
        let _ = ui.under_way(&name, label, Some(at));
    })?;
    let code = match ran {
        Ran::Done(outcome) => {
            settled(ui, &name, &outcome, next)?;
            if verbose {
                setup_text::full(&outcome, &mut ui.nested(), &mut notes)?;
            }
            u8::from(outcome.failed)
        }
        ran => {
            ui.nested().write_all(&said)?;
            let (code, text) = match ran {
                Ran::NoClient(_) => (0, "agents_none_found"),
                Ran::Exit(code) => (u8::from(code != 0), ""),
                _ => (0, "agents_none_selected"),
            };
            if !text.is_empty() {
                ui.row(Mark::Warn, &name, &say(text), "")?;
            }
            next.push(say("next_setup"));
            code
        }
    };
    ui.nested().write_all(&notes)?;
    Ok(code)
}

fn settled(
    ui: &mut View<impl Write>,
    name: &str,
    outcome: &Outcome,
    next: &mut Vec<String>,
) -> io::Result<()> {
    let agents = setup_outcome::agents(outcome);
    let fine = agents
        .iter()
        .filter(|agent| agent.problem.is_none())
        .count();
    let count = fill("rich_agents", &[("count", &fine.to_string())]);
    let mark = if fine == agents.len() {
        Mark::Ok
    } else {
        Mark::Warn
    };
    ui.row(mark, name, &count, "")?;
    // Those that need something are named; the others are only counted.
    outcome_lines(outcome, ui, next, false)
}

/// The pages of the host that this computer is signed in to.
fn address() -> Option<String> {
    let home = crate::profile::files::home().ok()?;
    let state = super::local::state(&home).ok()??;
    Some(shown(&state.host))
}

/// What is left to the person, in a frame that says whether anything is.
fn ready(doc: &Value, ui: &mut View<impl Write>, next: &[String], code: u8) -> io::Result<()> {
    let restart = [say("next_restart"), say("next_restart_refreshed")];
    let again = next.iter().any(|line| restart.contains(line));
    let others: Vec<_> = next.iter().filter(|line| !restart.contains(line)).collect();
    let (tone, title) = if code == 0 && others.is_empty() {
        (Tone::Good, "rich_ready")
    } else {
        (Tone::Care, "rich_almost")
    };
    let mut panel = Panel::new(tone, &say(title));
    if others.is_empty() && !again {
        panel = panel.say(&say("rich_nothing_left"));
    }
    for line in others {
        panel = panel.point(line);
    }
    if again {
        panel = panel.say(&say("rich_restart"));
    }
    if doc["remote"]["on"] == true
        && let Some(address) = address()
    {
        panel = panel.say(&fill("rich_anywhere", &[("address", &address)]));
    }
    if let Some(took) = ui.took() {
        let seconds = took.as_secs().max(1);
        let key = if seconds == 1 {
            "rich_second"
        } else {
            "rich_seconds"
        };
        panel = panel.foot(&fill(key, &[("count", &seconds.to_string())]));
    }
    ui.panel(&panel)
}
