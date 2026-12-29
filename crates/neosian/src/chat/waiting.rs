//! `neosian chat wait` and `neosian chat resume`: what a person or a client
//! gives them, for the wait in `wait.rs`.

use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use clap::Args;

use super::closed::Known;
use super::used::lines;
use super::wait::{Wait, here};

#[derive(Args)]
pub struct Waiting {
    /// The client's own ID of the session that listens (default: a new one).
    #[arg(long)]
    session: Option<String>,
    /// The agent that listens, such as claude-code.
    #[arg(long, default_value = "terminal")]
    agent: String,
    /// The project it works on (default: this directory's name).
    #[arg(long)]
    project: Option<String>,
    /// Print each message's text too, and mark it read.
    #[arg(long)]
    text: bool,
    /// End after the first message.
    #[arg(long)]
    once: bool,
    /// For an agent that runs this as a background command whose output starts a
    /// turn: print one line of words for each message that may start one, and
    /// nothing else; end with the agent.
    #[arg(long, conflicts_with_all = ["text", "attached"])]
    notices: bool,
    /// End after this many seconds.
    #[arg(long, value_name = "SECONDS")]
    timeout: Option<u64>,
    /// Follow standard input: `working`, `waiting` or `idle` says what the
    /// session does, any other line that it was used, and its end ends the wait.
    #[arg(long)]
    attached: bool,
}

pub fn wait(home: &Path, args: &Waiting, out: &mut impl Write) -> io::Result<u8> {
    let directory = std::env::current_dir()?;
    let native = args
        .session
        .clone()
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let (session, project) = here(home, (&args.agent, &native), &directory, args.attached);
    Wait {
        home,
        session: &session,
        agent: &args.agent,
        project: args.project.clone().or(project),
        text: args.text,
        once: args.once,
        notices: args.notices,
        used: args.attached.then(lines),
        known: args.attached.then(|| Known {
            agent: args.agent.clone(),
            native: native.clone(),
            directory: directory.clone(),
            model: None,
        }),
        closed: false,
        brief: false,
        timeout: args.timeout.map(Duration::from_secs),
        hand: None,
    }
    .run(out)
}

/// One listener for a machine, by a name a second one would take from it.
pub fn resume(home: &Path, out: &mut impl Write) -> io::Result<u8> {
    let device = crate::login::local::state(home).ok().flatten();
    let device = device.and_then(|state| state.device).map(|one| one.id);
    let session = format!("closed-{}", device.as_deref().unwrap_or("sessions"));
    Wait {
        home,
        session: &session,
        agent: "claude-code",
        project: None,
        text: false,
        once: false,
        notices: false,
        used: None,
        known: None,
        closed: true,
        brief: false,
        timeout: None,
        hand: None,
    }
    .run(out)
}
