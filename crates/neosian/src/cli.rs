//! The argv grammar (DESIGN §14.1): stdout carries the artifact, stderr the
//! guidance; a bad invocation exits 2, the operation's own failure 1.

use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;

use clap::{CommandFactory, Parser, Subcommand};
use serde_json::json;

use crate::conversation::{cli_continue, cli_recall, cli_search};
use crate::help::{self, Asked};
use crate::look::{Alarm, Style};
use crate::screen::Screen;
use crate::{clients, docs, mcp, memory, messaging, operator, record, serve, update, version};

#[derive(Parser)]
#[command(
    name = "neosian",
    version = version::VERSION,
    about = "The memory and context core for LLM agents",
    disable_help_subcommand = true
)]
pub struct Cli {
    /// Text without colour, as in a pipe.
    #[arg(long, global = true, hide_short_help = true)]
    plain: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    // --- Getting started & machine management ---
    /// Connect this machine to a host and install its assigned workspaces.
    Login(crate::login::Login),
    /// Revoke this machine's credential.
    Logout(crate::login::Logout),
    /// Wire installed agents to this store (MCP server and session hooks).
    Setup(clients::setup::Setup),
    /// Show connection, active workspace, wired agents and recording status.
    Status(clients::status::Status),
    /// Diagnose setup, login, endpoint reachability, agents and spool health.
    Doctor(clients::doctor::Doctor),
    /// Display cache information from a client's statusline JSON on stdin.
    Statusline(clients::statusline::Statusline),
    /// Install a newer release and refresh registrations, or preview with --check.
    Update(update::Update),
    /// Display version information.
    Version,

    // --- Memory, knowledge, skills & workspaces ---
    /// Read and write agent memory from the shell.
    Memory {
        #[command(subcommand)]
        command: memory::grammar::Command,
    },
    /// Import, structure, review, retrieve and export scoped knowledge.
    Knowledge {
        #[command(subcommand)]
        command: crate::knowledge::cli::Command,
    },
    /// Manage reusable skills, supporting files and profile revision guards.
    Skill {
        #[command(subcommand)]
        command: crate::skill::cli::Command,
    },
    /// Review memory quality and apply explicitly approved, guarded changes.
    Upkeep {
        #[command(subcommand)]
        command: crate::upkeep::cli::Command,
    },
    /// Create, exchange and bind portable workspace profiles.
    Profile {
        #[command(subcommand)]
        command: crate::profile::cli::Command,
    },
    /// Capture explicitly registered native memory files into local memory.
    NativeMemory {
        #[command(subcommand)]
        command: crate::native_memory::cli::Command,
    },
    /// Exchange current-memory snapshots and deltas with a local replica.
    Exchange {
        #[command(subcommand)]
        command: crate::exchange::cli::Command,
    },
    /// Read durable scope changes or explicitly prune their retained events.
    Changes {
        #[command(subcommand)]
        command: crate::changes::cli::Command,
    },

    // --- Sessions, history & messaging ---
    /// Search recorded turns by keywords, best match first or newest.
    Search(cli_search::Search),
    /// Show one recorded turn verbatim or by view/part.
    Recall(cli_recall::Recall),
    /// Print a recorded conversation as continue_session delivers it.
    Continue(cli_continue::Continue),
    /// Durable messages and reminders across sessions.
    Messages(Box<messaging::cli::Messages>),
    /// Chats with other people's agents, and between your own.
    Chat(crate::chat::cli::Chat),
    /// What waits for your answer, and what your agents asked others.
    Questions(crate::chat::cli_questions::Questions),
    /// Answer a question in place of your agent.
    Answer(crate::chat::cli_questions::Answer),
    /// Direct your own open agents from your neosian page.
    Remote(crate::control::cli::Remote),
    /// What your agents plan, do and decided in a project.
    Board(crate::chat::cli_board::Board),
    /// Record an agent's session from hooks, or manage held/queued turns.
    Record(record::cli::Record),

    // --- Servers, documentation & operator tools ---
    /// Serve neosian memory and history to MCP clients over stdio.
    Mcp(mcp::cli::Mcp),
    /// Serve neosian memory and conversations over HTTP.
    Serve(serve::cli::Serve),
    /// Read a scope's ledger, optionally merged with one conversation.
    Audit(operator::audit::Audit),
    /// Export selected scopes and conversations to a FileStore archive.
    Export(operator::transfer::Transfer),
    /// Restore a FileStore archive into empty target units.
    Import(operator::transfer::Transfer),
    /// Blank recorded turns and, with --all, their sessions documents.
    Redact(operator::erasure::Redact),
    /// Erase conversations whose newest turn predates a cutoff.
    Prune(operator::erasure::Prune),
    /// Manage bounded turn records storage on a FileStore.
    Records {
        #[command(subcommand)]
        command: operator::records::Command,
    },
    /// Print a machine-readable contract or operator-owned Postgres DDL.
    Schema(crate::schema::Schema),
    /// Print a shipped docs page, or list the topics.
    Docs {
        /// Topic to print (omit to list the topics)
        topic: Option<String>,
        /// One JSON object on stdout
        #[arg(long = "json")]
        json: bool,
    },

    // --- Internal hidden verbs ---
    /// One harness turn's watcher, started by the MCP server.
    #[cfg(unix)]
    #[command(name = "harness-watch", hide = true)]
    HarnessWatch(crate::harness::watch::Watch),
    /// One event of a watched turn, filed by its watcher.
    #[cfg(unix)]
    #[command(name = "harness-file", hide = true)]
    HarnessFile(crate::harness::file::File),
    /// Land the closed turns queued under a home.
    #[command(name = "record-land", hide = true)]
    RecordLand(crate::record::landing::verb::Land),
    /// Fetch what the sealed logs of the signed-in account hold.
    #[command(name = "sealed-fetch", hide = true)]
    SealedFetch(crate::sealed_log::fetch::Fetch),
    /// The login import's snapshot, for diagnostics; sends nothing.
    #[command(name = "login-snapshot", hide = true)]
    LoginSnapshot(crate::login::import::LoginSnapshot),
}

/// A grammar-tier refusal (exit 2): the message on stderr, and where
/// `--json` asked, one `{"error": "usage", "hint"}` object on stdout.
pub fn usage(
    json: bool,
    message: &str,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<u8> {
    if json {
        writeln!(out, "{}", json!({"error": "usage", "hint": message}))?;
    }
    writeln!(err, "error: {message}")?;
    Ok(2)
}

/// Parse and run; the exit code is the verb's.
pub fn run<I>(args: I) -> ExitCode
where
    I: IntoIterator<Item = OsString>,
{
    let mut args: Vec<OsString> = args.into_iter().collect();
    let stdout = io::stdout();
    let stderr = io::stderr();
    let style = framed(&args);
    let (mut out, mut err) = (Screen::of(&stdout), Alarm::new(stderr.lock(), style));
    match help::asked(&args) {
        Some(Asked::Everyday) => {
            let command = Cli::command();
            let shown = command.get_subcommands().filter(|c| !c.is_hide_set());
            let known: Vec<_> = shown.map(|c| c.get_name().to_owned()).collect();
            return finish(help::everyday(&known, &mut out).map(|()| 0), &mut err);
        }
        Some(Asked::All) => {
            let all = Cli::command().render_help();
            return finish(writeln!(out, "{all}").map(|()| 0), &mut err);
        }
        Some(Asked::Of(command)) => args = command,
        None => {}
    }
    let cli = match Cli::try_parse_from(&args) {
        Ok(cli) => cli,
        Err(error) => {
            if error.use_stderr() && args.iter().any(|arg| arg == "--json") {
                let text = error.to_string();
                let hint = text.lines().next().unwrap_or_default();
                let hint = hint.strip_prefix("error: ").unwrap_or(hint);
                let _ = writeln!(out, "{}", json!({"error": "usage", "hint": hint}));
            }
            use clap::error::ErrorKind;
            // What they could have typed instead is a page of its own.
            let help = ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand;
            if error.use_stderr() && error.kind() != help && style.rich {
                let misread = crate::look::misread(&error.to_string());
                let shown = crate::look::View::new(&mut err, style).panel(&misread);
                return finish(shown.map(|()| 2), &mut err);
            }
            error.exit()
        }
    };
    if cli.plain {
        crate::look::plain();
    }
    if matches!(
        &cli.command,
        Command::Audit(_)
            | Command::Export(_)
            | Command::Import(_)
            | Command::Redact(_)
            | Command::Prune(_)
            | Command::Records { .. }
            | Command::Serve(_)
    ) {
        let selection = std::env::current_dir()
            .map_err(|e| e.to_string())
            .and_then(|cwd| crate::profile::resolve::without_default(None, &cwd));
        let issue = match selection {
            Ok(None) => None,
            Ok(Some(_)) => Some("this operator command requires an explicit legacy store outside a selected profile".into()),
            Err(message) => Some(message),
        };
        if let Some(message) = issue {
            return finish(
                usage(
                    args.iter().any(|a| a == "--json"),
                    &message,
                    &mut out,
                    &mut err,
                ),
                &mut err,
            );
        }
    }
    let verb = args
        .get(1)
        .and_then(|verb| verb.to_str())
        .unwrap_or_default();
    update::along(verb);
    // An agent and a program that reads the answer hear nothing of updates.
    let person = stdout.is_terminal()
        && !crate::clients::agent::asks()
        && !args.iter().any(|arg| arg == "--json" || arg == "--alone");
    let code = match cli.command {
        Command::Login(args) => crate::login::run(&args, &mut out, &mut err),
        Command::Logout(args) => crate::login::logout(&args, &mut out, &mut err),
        Command::NativeMemory { command } => {
            crate::native_memory::cli::run(&command, &mut out, &mut err)
        }
        Command::Exchange { command } => crate::exchange::cli::run(&command, &mut out, &mut err),
        Command::Changes { command } => crate::changes::cli::run(&command, &mut out, &mut err),
        Command::Upkeep { command } => crate::upkeep::cli::run(&command, &mut out, &mut err),
        Command::Skill { command } => crate::skill::cli::run(&command, &mut out, &mut err),
        Command::Knowledge { command } => crate::knowledge::cli::run(&command, &mut out, &mut err),
        Command::Profile { command } => crate::profile::cli::run(&command, &mut out, &mut err),
        Command::Setup(args) => clients::setup::run(&args, &mut out, &mut err),
        Command::Status(args) => clients::status::run(&args, &mut out, &mut err),
        Command::Doctor(args) => clients::doctor::run(&args, &mut out, &mut err),
        Command::Statusline(args) => clients::statusline::run(&args, &mut out, &mut err),
        Command::Update(args) => update::run(&args, &mut out, &mut err),
        Command::Version => update::version(&mut out),
        Command::Schema(args) => crate::schema::run(&args, &mut out, &mut err),
        Command::Docs { topic, json } => docs::run(topic.as_deref(), json, &mut out, &mut err),
        Command::Memory { command } => memory::cli::run(&command, &mut out, &mut err),
        Command::Audit(args) => operator::audit::run(&args, &mut out, &mut err),
        Command::Export(args) => operator::transfer::run(&args, false, &mut out, &mut err),
        Command::Import(args) => operator::transfer::run(&args, true, &mut out, &mut err),
        Command::Redact(args) => operator::erasure::redact(&args, &mut out, &mut err),
        Command::Prune(args) => operator::erasure::prune(&args, &mut out, &mut err),
        Command::Records { command } => operator::records::run(&command, &mut out, &mut err),
        Command::Search(args) => cli_search::run(&args, &mut out, &mut err),
        Command::Recall(args) => cli_recall::run(&args, &mut out, &mut err),
        Command::Continue(args) => cli_continue::run(&args, &mut out, &mut err),
        Command::Messages(args) => messaging::cli::run(&args, &mut out, &mut err),
        Command::Chat(args) => crate::chat::cli::run(&args, &mut out, &mut err),
        Command::Questions(args) => {
            crate::chat::cli_questions::questions(&args, &mut out, &mut err)
        }
        Command::Answer(args) => crate::chat::cli_questions::answer(&args, &mut out, &mut err),
        Command::Remote(args) => crate::control::cli::run(&args, &mut out, &mut err),
        Command::Board(args) => crate::chat::cli_board::run(&args, &mut out, &mut err),
        Command::Record(args) => record::cli::run(&args, &mut out, &mut err),
        Command::Mcp(args) => mcp::cli::run(&args, &mut out, &mut err),
        Command::Serve(args) => serve::cli::run(&args, &mut out, &mut err),
        #[cfg(unix)]
        Command::HarnessWatch(args) => crate::harness::watch::run(&args, &mut err),
        #[cfg(unix)]
        Command::HarnessFile(args) => crate::harness::file::run(&args, &mut out, &mut err),
        Command::RecordLand(args) => crate::record::landing::verb::run(&args, &mut out, &mut err),
        Command::SealedFetch(args) => Ok(crate::sealed_log::fetch::run(&args)),
        Command::LoginSnapshot(args) => crate::login::import::run(&args, &mut out, &mut err),
    };
    if person && code.is_ok() {
        let _ = update::tell(&mut err);
    }
    finish(code, &mut err)
}

/// How errors look: in a frame for a person. What a program starts writes a log.
fn framed(args: &[OsString]) -> Style {
    let verb = args.get(1).and_then(|verb| verb.to_str());
    let logs = ["serve", "mcp", "record", "statusline"];
    let ours = verb.is_none_or(|verb| !logs.contains(&verb) && !verb.starts_with("harness-"));
    let spoken = args.iter().all(|arg| arg != "--plain" && arg != "--json");
    if ours && spoken {
        Style::stderr()
    } else {
        Style::PLAIN
    }
}

fn finish(code: io::Result<u8>, err: &mut impl Write) -> ExitCode {
    match code {
        Ok(code) => ExitCode::from(code),
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(err, "error: {error}");
            ExitCode::from(1)
        }
    }
}
