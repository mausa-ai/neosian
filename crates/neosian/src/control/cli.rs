//! `neosian remote`: turning remote control of this computer's open agents on
//! and off, and the process beside each session. A sign-in brings the person's key
//! along; without it the browser hands it over here. Nothing here sends a prompt.

use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use clap::{Args, Subcommand};
use serde_json::json;

use super::prepare::{self, context};
use super::signed::Place;
use super::switch::{self, Switch};
use super::words::{fill, say, why};
use super::{Signed, attach, signed_in};
#[cfg(unix)]
use super::{start, typed};
use crate::chat::host::Fail;
use crate::chat::machine::{self, Asking};
use crate::clients::{context::Context, remote_install, runner};
use crate::look::{self, Mark};

/// How long a person has to allow the computer in the browser.
const PATIENCE: Duration = Duration::from_secs(600);
const LOOK: Duration = Duration::from_secs(2);
/// The programs whose sessions can be directed when this command starts them, and
/// neosian's name for the agent.
#[cfg(unix)]
const STARTED: &[(&str, &str)] = &[
    ("codex", "codex"),
    ("muse", "muse-code"),
    ("vibe", "vibe"),
    ("agy", "agy"),
];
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
    /// Turn it on for this computer. The first time your browser asks for your passkey.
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
    /// Start Mistral Vibe so that you can direct it from your page too.
    #[cfg(unix)]
    Vibe(Start),
    /// Start Antigravity so that you can direct it from your page too.
    #[cfg(unix)]
    Agy(Start),
    /// Becomes the program, in the terminal that neosian made for it.
    #[cfg(unix)]
    #[command(hide = true)]
    Within(Start),
    /// What a hook of such a program runs: it hands over what it was given.
    #[cfg(unix)]
    #[command(hide = true)]
    Hook {
        program: String,
        socket: std::path::PathBuf,
    },
    /// What the plugin of an open session runs beside it.
    #[command(hide = true)]
    Attach(attach::Attach),
    /// What a plugin waits on while a person thinks: it says nothing and ends
    /// with its input.
    #[command(hide = true)]
    Hold,
}

fn failed(reason: &str, json: bool, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    if json {
        writeln!(out, "{}", json!({"error": "remote", "hint": reason}))?;
    }
    look::trouble(err, reason)?;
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
        #[cfg(unix)]
        Command::Vibe(start) => started(&home, "vibe", &start.args, start::vibe, err),
        #[cfg(unix)]
        Command::Agy(start) => started(&home, "agy", &start.args, start::agy, err),
        #[cfg(unix)]
        Command::Within(start) => {
            let (program, args) = start
                .args
                .split_first()
                .ok_or(io::ErrorKind::InvalidInput)?;
            Err(typed::terminal::become_program(program.as_ref(), args))
        }
        #[cfg(unix)]
        Command::Hook { program, socket } => typed::line::hook(program, socket, out),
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
    let Some(switch) = switch::read(home) else {
        return failed(&say("needs_on"), false, &mut io::sink(), err);
    };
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
    // While it is off the session waits for the person to turn it on.
    let key = if switch.on { "start_on" } else { "start_off" };
    writeln!(err, "{}", fill(key, &[("page", &page)]))?;
    start(home, &program, args).or_else(|reason| failed(&reason, false, &mut io::sink(), err))
}

fn on(home: &Path, json: bool, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    // A login from before the host offered this learns of it here.
    let looked = crate::login::rediscover(home, |found| found.remote_endpoint.is_some());
    let ready = looked
        .map_err(Fail::Said)
        .and_then(|()| signed_in(home, 15));
    let signed = match ready {
        Ok(signed) if machine::messages_only(home) || Place::of(&signed.state).is_none() => {
            return failed(&say("code_remote_not_included"), json, out, err);
        }
        Ok(signed) => signed,
        Err(fail) => return failed(&why(&fail), json, out, err),
    };
    let turned = match switch::turn(home, true) {
        Ok(Some(switch)) => Ok(switch),
        // The person's browser has not handed their key over yet.
        Ok(None) => asked(home, &signed, json, out, err)?,
        Err(message) => Err(message),
    };
    let switch = match turned {
        Ok(switch) => switch,
        Err(reason) => return failed(&reason, json, out, err),
    };
    match prepare::tell(home, &switch) {
        Ok(_) => {}
        Err(Fail::Unreachable) => look::warn(err, &say("on_untold"))?,
        Err(fail) => {
            let _ = switch::turn(home, false);
            return failed(&why(&fail), json, out, err);
        }
    }
    prepared(&signed, json, out, err)
}

type Turned = std::result::Result<Switch, String>;

/// Ask in the browser, where the person's passkey makes the key that this computer has to
/// know, and wait for it.
fn asked(
    home: &Path,
    signed: &Signed,
    json: bool,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<Turned> {
    let asking = match Asking::open(home) {
        Ok(asking) => asking,
        Err(fail) => return Ok(Err(why(&fail))),
    };
    let page = &asking.page;
    if json {
        writeln!(out, "{}", json!({"event": "approve", "url": page}))?;
        out.flush()?;
    } else {
        writeln!(err, "{}\n  {page}\n{}", say("on_open"), say("on_wait"))?;
    }
    crate::login::device::open_browser(page);
    let until = Instant::now() + PATIENCE;
    while Instant::now() < until {
        std::thread::sleep(LOOK);
        match asking.answer(home) {
            Ok(Some(given)) => {
                let key = (&*given.signer, &*given.passkey);
                return Ok(switch::keep(home, &signed.state, key, true));
            }
            // Not yet, or a moment without the host.
            Ok(None) | Err(Fail::Unreachable) => {}
            Err(fail) => return Ok(Err(why(&fail))),
        }
    }
    Ok(Err(say("on_expired")))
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
        look::note(out, Mark::Ok, &fill("start_with", &words))?;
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
    let done = prepare::agents(&context);
    for (client, reason) in &done.failed {
        let words = [("agent", label(client)), ("why", &*one_line(reason))];
        look::warn(err, &fill("on_failed", &words))?;
    }
    let (agents, code) = (done.agents, u8::from(!done.failed.is_empty()));
    let start = startable(&context);
    if json {
        let row = json!({"event": "on", "agents": agents, "start": start, "url": signed.page()});
        return writeln!(out, "{row}").map(|()| code);
    }
    if agents.is_empty() {
        if !start.is_empty() {
            look::note(out, Mark::Ok, &fill("on_alone", &[("page", signed.page())]))?;
        } else if code == 0 {
            look::note(out, Mark::Warn, &say("on_none"))?;
        }
        return tell_startable(&start, out).map(|()| code);
    }
    let names = agents
        .iter()
        .map(|client| label(client))
        .collect::<Vec<_>>();
    let words = [("agents", &*names.join(", ")), ("page", signed.page())];
    look::note(out, Mark::Ok, &fill("on_done", &words))?;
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
    let switch = match switch::turn(home, false) {
        Ok(switch) => switch,
        Err(message) => return failed(&message, json, out, err),
    };
    // The host hears it from the next open session, if not now.
    let told = switch.is_none_or(|now| prepare::tell(home, &now).is_ok());
    if !told {
        look::warn(err, &say("off_untold"))?;
    }
    if json {
        writeln!(out, "{}", json!({"event": "off", "host_told": told}))?;
    } else {
        look::note(out, Mark::Off, &say("off_done"))?;
    }
    Ok(0)
}

fn status(home: &Path, json: bool, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let switch = switch::read(home);
    let mut on = switch.as_ref().is_some_and(|now| now.on);
    let mut untold = false;
    if let Some(now) = &switch {
        match prepare::tell(home, now) {
            // Turned off in the web app since, while no session was open to hear it.
            Ok(told) if on && !told.on => {
                let _ = switch::turned_off(home);
                // So that turning it on there again is for the switch as it stands now.
                if let Some(now) = switch::read(home) {
                    let _ = prepare::tell(home, &now);
                }
                on = false;
            }
            // Turned on there: the next session that opens takes it, with its proof.
            Ok(told) => on = told.on,
            Err(Fail::Unreachable) => untold = true,
            Err(fail) => return failed(&why(&fail), json, out, err),
        }
    }
    let signed = match signed_in(home, 15) {
        Ok(signed) => signed,
        Err(fail) => return failed(&why(&fail), json, out, err),
    };
    let (agents, start): (Vec<&str>, _) = context().map_or((vec![], vec![]), |context| {
        let on = |client: &&str| remote_install::status(client, &context)["enabled"] == true;
        let agents = remote_install::CLIENTS.into_iter().filter(on).collect();
        (agents, startable(&context))
    });
    if json {
        let status = if on { "on" } else { "off" };
        let row = json!({"status": status, "agents": agents, "start": start,
            "url": signed.page()});
        return writeln!(out, "{row}").map(|()| 0);
    }
    if untold {
        look::warn(err, &say("status_untold"))?;
    }
    let (key, mark) = match (on, &switch) {
        (true, _) => ("status_allowed", Mark::Ok),
        (false, Some(_)) => ("status_off", Mark::Off),
        (false, None) => ("status_never", Mark::Off),
    };
    look::note(out, mark, &fill(key, &[("page", signed.page())]))?;
    if on {
        if !agents.is_empty() || start.is_empty() {
            look::note(out, Mark::Ok, &which(&agents))?;
        }
        tell_startable(&start, out)?;
    }
    Ok(0)
}
