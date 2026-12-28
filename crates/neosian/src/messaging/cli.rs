//! The mailbox CLI shares its command service with MCP and its flags with memory.

use std::env;
use std::io::{self, IsTerminal, Write};
use std::path::Path;

use clap::Args;
use serde_json::{Value, json};

use super::dispatch::{AUDIENCES, Asker, COMMANDS, DELIVERIES, STATUSES, answer, scope_of};
use super::handle::{self, Handle};
use super::mailbox::Mailbox;
use super::page::{self, Asked, Page};
use super::repeat::EVERY;
use super::waking::Switch;
use crate::cli::usage;
use crate::conversation::Error;
use crate::look::when::Clock;
use crate::memory::cli::{envelope, render};
use crate::memory::dispatch::{Memory, Outcome};
use crate::memory::grammar::Flags;
use crate::memory::mounts::Refusal;

/// Durable messages and reminders.
#[derive(Args)]
pub struct Messages {
    /// What to do. `mute` stops showing due reminders and new messages to
    /// sessions on this machine, `unmute` shows them again; `open` opens the
    /// reminders page of the web app.
    #[arg(value_parser = verbs())]
    command: String,
    /// The message's name as `list` shows it, such as `4c1f09ae.3`: the start of its
    /// ID, and which time of it is meant.
    #[arg(value_name = "NAME", conflicts_with = "message_id")]
    name: Option<String>,
    #[command(flatten)]
    flags: Flags,
    /// Destination scope or mount (default: project, then the first mount).
    #[arg(long)]
    target: Option<String>,
    /// The session that changes a message; a person at a terminal needs none.
    #[arg(long)]
    session: Option<String>,
    #[arg(long)]
    message_id: Option<String>,
    #[arg(long, allow_hyphen_values = true)]
    body: Option<String>,
    #[arg(long)]
    conversation: Option<String>,
    #[arg(long)]
    due_at: Option<String>,
    /// Whom a reminder is for: the user, who has to be told, or an agent that
    /// can do the work alone. Say it with every due time.
    #[arg(long = "for", value_parser = AUDIENCES)]
    audience: Option<String>,
    /// Come back daily, weekly or monthly, at the same time of day.
    #[arg(long, value_parser = EVERY)]
    repeat: Option<String>,
    /// The last day of a repeating reminder, such as 2027-06-30.
    #[arg(long)]
    until: Option<String>,
    /// The timezone of a repeating reminder (default: this machine's).
    #[arg(long)]
    timezone: Option<String>,
    /// With `complete`: the work could not be done, so the user is told why.
    #[arg(long)]
    failed: bool,
    /// With `wake-on`: also sessions that run tools without asking.
    #[arg(long)]
    unasked: bool,
    #[arg(long)]
    about: Option<String>,
    #[arg(long)]
    token: Option<String>,
    #[arg(long, allow_hyphen_values = true)]
    outcome: Option<String>,
    #[arg(long, allow_negative_numbers = true)]
    turn: Option<i64>,
    #[arg(long, allow_negative_numbers = true)]
    delay_seconds: Option<i64>,
    #[arg(long, allow_negative_numbers = true)]
    about_turn: Option<i64>,
    /// Mounted document to reference; its current version is captured, never its body.
    #[arg(long)]
    context: Option<String>,
    #[arg(long)]
    context_version: Option<u64>,
    #[arg(long)]
    change_id: Option<String>,
    #[arg(long, allow_negative_numbers = true)]
    occurrence: Option<i64>,
    #[arg(long, value_parser = DELIVERIES, default_value = "next_activity")]
    delivery: String,
    /// Which to list (default: every open one; with `--json`, `unread`).
    #[arg(long, value_parser = STATUSES)]
    status: Option<String>,
    /// How many to list, up to 500 (default: 20; with `--json`, 50).
    #[arg(long, allow_negative_numbers = true)]
    limit: Option<i64>,
    /// Only messages with this text anywhere in them, whatever its letters' case.
    #[arg(long = "match", value_name = "TEXT")]
    matching: Option<String>,
    #[arg(long)]
    actionable: bool,
}

/// The session of a person who changes a message by hand. Agents name their own.
const PERSON: &str = "person";

/// Whether someone types here, and not an agent or a script.
fn person() -> bool {
    io::stdin().is_terminal() && !crate::clients::agent::asks()
}

/// The tool's commands, and the person's own for this machine.
fn verbs() -> clap::builder::PossibleValuesParser {
    COMMANDS.into_iter().chain(OWN).into()
}

const OWN: [&str; 5] = ["mute", "unmute", "wake-on", "wake-off", "open"];

pub fn run(args: &Messages, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let flags = &args.flags;
    if let Some(command) = Some(&args.command).filter(|c| args.name.is_some() && takes_none(c)) {
        let message = format!("messages {command} takes no message name");
        return usage(flags.json, &message, out, err);
    }
    if OWN.contains(&args.command.as_str()) {
        let home = crate::home::home()?;
        if args.command == "open" {
            return open(&home, flags.json, out, err);
        }
        let key = match (args.command.as_str(), args.unasked) {
            ("mute", _) => {
                super::glance::mute(&home, true)?;
                "muted_now"
            }
            ("unmute", _) => {
                super::glance::mute(&home, false)?;
                "unmuted"
            }
            ("wake-off", _) => {
                Switch::Off.set(&home)?;
                "wake_off"
            }
            (_, false) => {
                Switch::On.set(&home)?;
                "wake_on"
            }
            (_, true) => {
                Switch::Unasked.set(&home)?;
                "wake_unasked"
            }
        };
        let said = crate::assets::quoted(crate::assets::MESSAGES, key);
        let mut said = said.expect("messages.yaml carries each");
        for (note, holds) in [
            ("wake_refused", super::waking::refused(&home)),
            ("wake_needs_chat", !crate::chat::machine::allowed(&home)),
        ] {
            if holds && args.command == "wake-on" {
                let more = crate::assets::quoted(crate::assets::MESSAGES, note);
                said = format!("{said} {}", more.expect("messages.yaml carries each"));
            }
        }
        let outcome = Outcome::ok(said);
        return render(&outcome, flags.json, out, err);
    }
    let cwd = env::current_dir()?;
    let selected = match flags.select(&cwd) {
        Ok(selected) => selected,
        Err(message) => return usage(flags.json, &message, out, err),
    };
    let (mounts, actor) = match flags.selected_settings(&cwd, &selected) {
        Ok(settings) => settings,
        Err(Refusal::Usage(message)) => return usage(flags.json, &message, out, err),
        Err(Refusal::Memory(error)) => {
            writeln!(err, "error: [{}] {}", error.code, error.message)?;
            return Ok(2);
        }
    };
    let handle = match args.name.as_deref().map(Handle::parse).transpose() {
        Ok(handle) => handle,
        Err(message) => return usage(flags.json, &message, out, err),
    };
    if args.matching.is_some() && args.command != "list" {
        return usage(flags.json, "--match belongs to messages list", out, err);
    }
    let target = args.target.clone().or_else(|| {
        (args.command != "list" && handle.is_none()).then(|| {
            let project = mounts.iter().find(|mount| mount.path == "project");
            project.unwrap_or(&mounts[0]).scope.clone()
        })
    });
    let status = args.status.as_deref();
    // A person asks what there is; a program's answer stays what it was.
    let whole = args.command == "list" && !flags.json && status.is_none();
    let by_hand = args.session.is_none() && person();
    let changes = !takes_none(&args.command);
    let mut arguments = json!({
        "command": args.command,
        "scope": target,
        "session": args.session.as_deref().or((by_hand && changes).then_some(PERSON)),
        "message_id": args.message_id,
        "body": args.body,
        "conversation": args.conversation,
        "turn": args.turn,
        "delivery": args.delivery,
        "actionable": args.actionable,
        "due_at": args.due_at,
        "delay_seconds": args.delay_seconds,
        "for": args.audience,
        "repeat": args.repeat,
        "until": args.until,
        "timezone": args.timezone,
        "failed": args.failed,
        "about": args.about,
        "about_turn": args.about_turn,
        "context": args.context,
        "context_version": args.context_version,
        "change_id": args.change_id,
        "occurrence": args.occurrence,
        "token": args.token,
        "outcome": args.outcome,
        "match": args.matching,
        "status": status.unwrap_or(if whole { "waiting" } else { "unread" }),
        "limit": args.limit.unwrap_or(if flags.json { 50 } else { 20 }),
    });
    let store = match selected.open() {
        Ok(store) => store,
        Err(error) => {
            return render(
                &Outcome::fail(Error::from(error).text()),
                flags.json,
                out,
                err,
            );
        }
    };
    let memory = Memory {
        store,
        mounts,
        actor,
    };
    if let Some(handle) = handle {
        let mailbox = Mailbox::of_mounts(memory.store.as_ref(), &memory.mounts, None);
        let within = target.as_deref().map(|target| scope_of(&memory, target));
        match handle::find(&mailbox, within, &handle.id, args.command != "view") {
            Ok((scope, id)) => {
                arguments["scope"] = scope.into();
                arguments["message_id"] = id.into();
            }
            Err(error) => {
                return render(&Outcome::fail(error.text()), flags.json, out, err);
            }
        }
        if args.occurrence.is_none() {
            arguments["occurrence"] = json!(handle.occurrence);
        }
    }
    let asker = Asker {
        person: by_hand,
        page: !flags.json,
    };
    let arguments = arguments.as_object().expect("argument object");
    let outcome = answer(&memory, arguments, asker);
    let page = Page {
        mounts: &memory.mounts,
        clock: Clock::here(),
    };
    if flags.json {
        let data = |text: &str| serde_json::from_str(text).unwrap_or_else(|_| text.into());
        writeln!(out, "{}", envelope(&outcome, data))?;
        return Ok(u8::from(outcome.result.is_err()));
    }
    let text = outcome.result.as_deref().ok();
    let Some(found) = text.and_then(|text| serde_json::from_str::<Value>(text).ok()) else {
        return render(&outcome, false, out, err);
    };
    match args.command.as_str() {
        "list" => {
            if let Some(cut) = page::cut(&found).filter(|_| !io::stdout().is_terminal()) {
                writeln!(err, "note: {cut}")?;
            }
            page.list(&found, args.asked(), out)?;
        }
        "view" => page.view(&found, out)?,
        change => page.changed(change, &found, out)?,
    }
    if let Some(hint) = &outcome.reminder {
        writeln!(err, "hint: {hint}")?;
    }
    Ok(0)
}

impl Messages {
    fn asked(&self) -> Asked<'_> {
        Asked {
            status: self.status.as_deref(),
            text: self.matching.as_deref(),
        }
    }
}

/// The reminders page of the web app, where they can be done and put off.
fn open(home: &Path, json: bool, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let login = crate::login::local::state(home).ok().flatten();
    let Some(login) = login.filter(|_| !crate::chat::machine::messages_only(home)) else {
        let said = "the page is part of neosian cloud, and this machine is not signed in to it; \
                    neosian messages list shows the messages here";
        return render(&Outcome::fail(said), json, out, err);
    };
    let page = crate::login::host::page(&login.host, "/reminders");
    if !crate::clients::agent::asks() {
        crate::login::device::open_browser(&page);
    }
    render(&Outcome::ok(page), json, out, err)
}

/// The commands that are about no message that is there already.
fn takes_none(command: &str) -> bool {
    matches!(command, "send" | "list") || OWN.contains(&command)
}
