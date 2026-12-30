//! `neosian remote`: turning remote control of this computer's open agents on
//! and off, and the process beside each session. The person allows it in their
//! browser; nothing here can do that part, and nothing here sends a prompt.

use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use clap::{Args, Subcommand};
use serde::Deserialize;
use serde_json::json;

#[cfg(unix)]
use super::start;
use super::words::{fill, say, why};
use super::{Signed, attach, signed_in, switch};
use crate::chat::host::{Fail, Result};
use crate::clients::{context::Context, remote_install, runner};

/// How long a person has to allow the computer in the browser.
const PATIENCE: Duration = Duration::from_secs(600);
const LOOK: Duration = Duration::from_secs(2);
/// The programs whose sessions can be directed when this command starts them, and
/// neosian's name for the agent.
#[cfg(unix)]
const STARTED: &[(&str, &str)] = &[("codex", "codex"), ("muse", "muse-code")];
#[cfg(not(unix))]
const STARTED: &[(&str, &str)] = &[];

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

#[cfg(unix)]
#[derive(Args)]
struct Start {
    /// What the agent's own command takes, such as resume --last.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    args: Vec<std::ffi::OsString>,
}

#[derive(Subcommand)]
enum Command {
    /// Ask for remote control of this computer, and allow it in your browser.
    On(Shared),
    /// Turn it off, for every open session at once.
    Off(Shared),
    /// Show whether it is on, and for which agents.
    Status(Shared),
    /// Start Codex so that you can direct it from your page too.
    #[cfg(unix)]
    Codex(Start),
    /// Start Muse Code so that you can direct it from your page too.
    #[cfg(unix)]
    Muse(Start),
    /// What the plugin of an open session runs beside it.
    #[command(hide = true)]
    Attach(attach::Attach),
    /// What a plugin waits on while a person thinks: it says nothing and ends
    /// with its input.
    #[command(hide = true)]
    Hold,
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
        #[cfg(unix)]
        Command::Codex(start) => started(&home, "codex", &start.args, start::codex, err),
        #[cfg(unix)]
        Command::Muse(start) => started(&home, "muse", &start.args, start::muse, err),
        Command::Attach(args) => attach::run(&home, args, out),
        Command::Hold => io::copy(&mut io::stdin(), &mut io::sink()).map(|_| 0),
    }
}

/// Start an agent's own terminal, and the way to it beside.
#[cfg(unix)]
fn started(
    home: &Path,
    name: &str,
    args: &[std::ffi::OsString],
    start: fn(&Path, &Path, &[std::ffi::OsString]) -> std::result::Result<u8, String>,
    err: &mut impl Write,
) -> io::Result<u8> {
    if !switch::is_on(home) {
        return failed(&say("off_here"), false, &mut io::sink(), err);
    }
    let ready = || -> std::result::Result<_, String> {
        let context = Context::new().map_err(|error| error.to_string())?;
        let missing = || fill("start_missing", &[("agent", label(name))]);
        let program = runner::which(name, &context.env).ok_or_else(missing)?;
        let signed = signed_in(home, 15).map_err(|fail| why(&fail))?;
        Ok((program, signed.page().to_owned()))
    };
    let (program, page) = match ready() {
        Ok(found) => found,
        Err(reason) => return failed(&reason, false, &mut io::sink(), err),
    };
    writeln!(err, "{}", fill("start_on", &[("page", &page)]))?;
    start(home, &program, args).or_else(|reason| failed(&reason, false, &mut io::sink(), err))
}

fn on(home: &Path, json: bool, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let ask = || {
        // A login from before the host offered this learns of it here.
        crate::login::rediscover(home, |found| found.remote_endpoint.is_some())
            .map_err(Fail::Said)?;
        let signed = signed_in(home, 15)?;
        let mut asked: Permission = signed.host.put("machine", &json!({}))?;
        // It was turned off here while the host could not be told. That took the
        // person's click back, so it needs a new one.
        if asked.state == "allowed" && !switch::is_on(home) {
            signed.host.delete("machine")?;
            asked = signed.host.put("machine", &json!({}))?;
        }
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

/// An agent as its person knows it, by the name of its program or of the client.
fn label(name: &str) -> &str {
    let client = STARTED.iter().find(|(program, _)| *program == name);
    let client = client.map_or(name, |(_, client)| client);
    crate::clients::targets::label(client).unwrap_or(name)
}

/// Those of `STARTED` that are installed here.
fn startable(context: &Context) -> Vec<&'static str> {
    let here = |name: &&str| runner::which(name, &context.env).is_some();
    let names = STARTED.iter().map(|(name, _)| *name);
    names.filter(here).collect()
}

fn tell_startable(names: &[&str], out: &mut impl Write) -> io::Result<()> {
    for name in names {
        let words = [("agent", label(name)), ("client", name)];
        writeln!(out, "{}", fill("start_with", &words))?;
    }
    Ok(())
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
    let start = startable(&context);
    if json {
        let row = json!({"event": "on", "agents": agents, "start": start, "url": signed.page()});
        return writeln!(out, "{row}").map(|()| code);
    }
    if agents.is_empty() {
        if !start.is_empty() {
            writeln!(out, "{}", fill("on_alone", &[("page", signed.page())]))?;
        } else if code == 0 {
            writeln!(out, "{}", say("on_none"))?;
        }
        return tell_startable(&start, out).map(|()| code);
    }
    let names = agents
        .iter()
        .map(|client| label(client))
        .collect::<Vec<_>>();
    let words = [("agents", &*names.join(", ")), ("page", signed.page())];
    writeln!(out, "{}", fill("on_done", &words))?;
    tell_startable(&start, out).map(|()| code)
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
    let (agents, start): (Vec<&str>, _) = context().map_or((vec![], vec![]), |context| {
        let on = |client: &&str| remote_install::status(client, &context)["enabled"] == true;
        let agents = remote_install::CLIENTS.into_iter().filter(on).collect();
        (agents, startable(&context))
    });
    let state = match (found.state.as_str(), here) {
        ("allowed", true) => "on",
        ("allowed", false) => "off_here",
        ("asked", _) => "asked",
        _ => "off",
    };
    if json {
        let row = json!({"status": state, "agents": agents, "start": start, "url": signed.page()});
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
        if !agents.is_empty() || start.is_empty() {
            writeln!(out, "{}", which(&agents))?;
        }
        tell_startable(&start, out)?;
    }
    Ok(0)
}
