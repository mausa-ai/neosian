//! `neosian remote`: turning remote control of this computer's open agents on
//! and off, and the process beside each session. The person allows it in their
//! browser; nothing here can do that part, and nothing here sends a prompt.

use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use clap::{Args, Subcommand};
use serde::Deserialize;
use serde_json::json;

use super::words::{fill, say, why};
use super::{Signed, attach, signed_in, switch};
use crate::chat::host::{Fail, Result};
use crate::clients::{context::Context, remote_install};

/// How long a person has to allow the computer in the browser.
const PATIENCE: Duration = Duration::from_secs(600);
const LOOK: Duration = Duration::from_secs(2);

/// Direct your own open agents from your neosian page.
#[derive(Args)]
pub struct Remote {
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct Shared {
    /// One JSON object on stdout.
    #[arg(long)]
    json: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Ask for remote control of this computer, and allow it in your browser.
    On(Shared),
    /// Turn it off, for every open session at once.
    Off(Shared),
    /// Show whether it is on, and for which agents.
    Status(Shared),
    /// What the plugin of an open session runs beside it.
    #[command(hide = true)]
    Attach(attach::Attach),
}

/// Where the host stands with this computer.
#[derive(Deserialize)]
struct Permission {
    state: String,
    #[serde(default)]
    code: Option<String>,
}

fn failed(reason: &str, json: bool, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    if json {
        writeln!(out, "{}", json!({"error": "remote", "hint": reason}))?;
    }
    writeln!(err, "{reason}")?;
    Ok(1)
}

pub fn run(args: &Remote, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let home = match crate::profile::files::home() {
        Ok(home) => home,
        Err(message) => return failed(&message, false, out, err),
    };
    match &args.command {
        Command::On(shared) => on(&home, shared.json, out, err),
        Command::Off(shared) => off(&home, shared.json, out, err),
        Command::Status(shared) => status(&home, shared.json, out, err),
        Command::Attach(args) => attach::run(&home, args, out),
    }
}

fn on(home: &Path, json: bool, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let ask = || {
        // A login from before the host offered this learns of it here.
        crate::login::rediscover(home, |found| found.remote_endpoint.is_some())
            .map_err(Fail::Said)?;
        let signed = signed_in(home, 15)?;
        let asked: Permission = signed.host.put("machine", &json!({}))?;
        Ok((signed, asked))
    };
    let (signed, asked) = match ask() {
        Ok(found) => found,
        Err(fail) => return failed(&why(&fail), json, out, err),
    };
    if asked.state != "allowed" {
        let code = asked.code.unwrap_or_default();
        let page = signed.page();
        if json {
            let row = json!({"event": "approve", "url": page, "code": code});
            writeln!(out, "{row}")?;
            out.flush()?;
        } else {
            let shown = fill("on_code", &[("code", &code)]);
            writeln!(err, "{}\n  {page}\n{shown}", say("on_open"))?;
            writeln!(err, "{}", say("on_wait"))?;
        }
        crate::login::device::open_browser(page);
        if let Err(reason) = allowed(&signed, &code) {
            return failed(&reason, json, out, err);
        }
    }
    if let Err(message) = switch::turn_on(home, &signed.state) {
        return failed(&message, json, out, err);
    }
    prepared(&signed, json, out, err)
}

/// Wait for the person. A moment without the host changes nothing.
fn allowed(signed: &Signed, code: &str) -> std::result::Result<(), String> {
    let until = Instant::now() + PATIENCE;
    while Instant::now() < until {
        std::thread::sleep(LOOK);
        let now: Permission = match signed.host.get("machine") {
            Ok(now) => now,
            Err(Fail::Unreachable) => continue,
            Err(fail) => return Err(why(&fail)),
        };
        match now.state.as_str() {
            "allowed" => return Ok(()),
            "asked" if now.code.as_deref() == Some(code) => {}
            // Somebody asked again: what is allowed then is not this request.
            "asked" => return Err(say("on_newer")),
            _ => return Err(say("on_refused")),
        }
    }
    Err(say("on_expired"))
}

fn context() -> std::result::Result<Context, String> {
    let mut context = Context::new().map_err(|error| error.to_string())?;
    context.binary(None)?;
    Ok(context)
}

fn label(client: &str) -> &str {
    crate::clients::targets::label(client).unwrap_or(client)
}

/// Install what the agents here need, and say which can be directed now.
fn prepared(
    signed: &Signed,
    json: bool,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<u8> {
    let context = match context() {
        Ok(context) => context,
        Err(message) => return failed(&message, json, out, err),
    };
    let (mut agents, mut code) = (vec![], 0);
    let clients = remote_install::CLIENTS.into_iter();
    for client in clients.filter(|client| remote_install::expected(client, &context)) {
        match remote_install::install(client, &context) {
            Ok(()) => agents.push(client),
            Err(reason) => {
                let words = [("agent", label(client)), ("why", &*one_line(&reason))];
                writeln!(err, "{}", fill("on_failed", &words))?;
                code = 1;
            }
        }
    }
    if json {
        let row = json!({"event": "on", "agents": agents, "url": signed.page()});
        return writeln!(out, "{row}").map(|()| code);
    }
    if agents.is_empty() {
        if code == 0 {
            writeln!(out, "{}", say("on_none"))?;
        }
        return Ok(code);
    }
    let names = agents
        .iter()
        .map(|client| label(client))
        .collect::<Vec<_>>();
    let words = [("agents", &*names.join(", ")), ("page", signed.page())];
    writeln!(out, "{}", fill("on_done", &words)).map(|()| code)
}

fn which(agents: &[&str]) -> String {
    if agents.is_empty() {
        return say("status_no_agent");
    }
    let names: Vec<&str> = agents.iter().map(|client| label(client)).collect();
    fill("status_agents", &[("agents", &names.join(", "))])
}

fn one_line(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(200).collect()
}

/// This computer first: from then on nothing gets through, whatever follows.
fn off(home: &Path, json: bool, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    if let Err(message) = switch::turn_off(home) {
        return failed(&message, json, out, err);
    }
    let told = signed_in(home, 15).and_then(|signed| signed.host.delete("machine"));
    let context = context();
    let mut removed = context.is_ok();
    for client in remote_install::CLIENTS {
        let gone = match &context {
            Ok(context) => remote_install::remove(client, context),
            Err(reason) => Err(reason.clone()),
        };
        if let Err(reason) = gone {
            let words = [("agent", label(client)), ("why", &*one_line(&reason))];
            writeln!(err, "{}", fill("off_failed", &words))?;
            removed = false;
        }
    }
    if told.is_err() {
        writeln!(err, "{}", say("off_untold"))?;
    }
    if json {
        let row = json!({"event": "off", "host_told": told.is_ok(), "removed": removed});
        writeln!(out, "{row}")?;
    } else {
        writeln!(out, "{}", say("off_done"))?;
    }
    Ok(u8::from(told.is_err() || !removed))
}

fn status(home: &Path, json: bool, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let look = || -> Result<(Signed, Permission)> {
        let signed = signed_in(home, 15)?;
        let found = signed.host.get("machine")?;
        Ok((signed, found))
    };
    let here = switch::is_on(home);
    let (signed, found) = match look() {
        Ok(found) => found,
        // What this computer lets through is known without the host.
        Err(Fail::Unreachable) if !here => return failed(&say("status_alone"), json, out, err),
        Err(fail) => return failed(&why(&fail), json, out, err),
    };
    let agents: Vec<&str> = context().map_or(vec![], |context| {
        let on = |client: &&str| remote_install::status(client, &context)["enabled"] == true;
        remote_install::CLIENTS.into_iter().filter(on).collect()
    });
    let state = match (found.state.as_str(), here) {
        ("allowed", true) => "on",
        ("allowed", false) => "off_here",
        ("asked", _) => "asked",
        _ => "off",
    };
    if json {
        let row = json!({"status": state, "agents": agents, "url": signed.page()});
        return writeln!(out, "{row}").map(|()| 0);
    }
    let code = found.code.unwrap_or_default();
    let words = [("page", signed.page()), ("code", &*code)];
    let key = match state {
        "on" => "status_allowed",
        "off_here" => "status_half",
        "asked" => "status_asked",
        _ => "status_off",
    };
    writeln!(out, "{}", fill(key, &words))?;
    if state == "on" {
        writeln!(out, "{}", which(&agents))?;
    }
    Ok(0)
}
