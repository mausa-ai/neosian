//! The mailbox CLI shares its command service with MCP and its flags with memory.

use std::env;
use std::io::{self, Write};

use clap::Args;
use serde_json::json;

use super::dispatch::{AUDIENCES, COMMANDS, DELIVERIES, STATUSES, dispatch};
use super::repeat::EVERY;
use crate::cli::usage;
use crate::conversation::Error;
use crate::memory::cli::render;
use crate::memory::dispatch::{Memory, Outcome};
use crate::memory::grammar::Flags;
use crate::memory::mounts::Refusal;

/// Durable messages and reminders.
#[derive(Args)]
pub struct Messages {
    /// What to do. `mute` stops showing due reminders and new messages to
    /// sessions on this machine, `unmute` shows them again.
    #[arg(value_parser = verbs())]
    command: String,
    #[command(flatten)]
    flags: Flags,
    /// Destination scope or mount (default: project, then the first mount).
    #[arg(long)]
    target: Option<String>,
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
    #[arg(long, value_parser = STATUSES, default_value = "unread")]
    status: String,
    #[arg(long, default_value_t = 50, allow_negative_numbers = true)]
    limit: i64,
    #[arg(long)]
    actionable: bool,
}

/// The tool's commands, and the person's two.
fn verbs() -> clap::builder::PossibleValuesParser {
    COMMANDS.into_iter().chain(["mute", "unmute"]).into()
}

pub fn run(args: &Messages, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let flags = &args.flags;
    if matches!(args.command.as_str(), "mute" | "unmute") {
        let home = crate::home::home()?;
        super::glance::mute(&home, args.command == "mute")?;
        let key = if args.command == "mute" {
            "muted_now"
        } else {
            "unmuted"
        };
        let said = crate::assets::quoted(crate::assets::MESSAGES, key);
        let outcome = Outcome::ok(said.expect("messages.yaml carries both"));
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
    let target = args.target.as_deref().or_else(|| {
        (args.command != "list").then(|| {
            mounts
                .iter()
                .find(|mount| mount.path == "project")
                .unwrap_or(&mounts[0])
                .scope
                .as_str()
        })
    });
    let arguments = json!({
        "command": args.command,
        "scope": target,
        "session": args.session,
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
        "status": args.status,
        "limit": args.limit,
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
    render(
        &dispatch(&memory, arguments.as_object().expect("argument object")),
        flags.json,
        out,
        err,
    )
}
