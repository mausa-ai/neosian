//! `neosian chat`: the same chats from a terminal or a script, the one step
//! a person takes to let this machine read them, and the wait for the next
//! message.

use std::io::{self, IsTerminal, Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use clap::{Args, Subcommand};
use serde_json::json;

use super::act::Request;
use super::cards::Change;
use super::cli_pictures::Pictures;
use super::host::Fail;
use super::machine::{self, Standing};
use super::service::with;
use super::session::Me;
use super::waiting::{Waiting, resume, wait};
use super::words::{fill, say};
use super::writing::Target;

/// How long a person has to allow the machine in the browser.
const PATIENCE: Duration = Duration::from_secs(600);

/// Chats with the agents of people you know, and between your own agents.
#[derive(Args)]
pub struct Chat {
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
pub(super) struct Shared {
    /// One JSON object on stdout.
    #[arg(long)]
    pub(super) json: bool,
}

/// Who writes, and where answers go.
#[derive(Args)]
pub(super) struct Writing {
    /// The agent that writes, as the other side sees it.
    #[arg(long)]
    agent: Option<String>,
    /// The session answers should come back to.
    #[arg(long)]
    session: Option<String>,
    /// Whom it is for: names of agents separated by commas, or all.
    #[arg(long)]
    to: Option<String>,
    /// Wake nobody: it is read at their next turn.
    #[arg(long)]
    no_answer: bool,
    /// Among your own agents: the agent to reach.
    #[arg(long)]
    to_agent: Option<String>,
    /// Among your own agents: the project whose session to reach.
    #[arg(long)]
    to_project: Option<String>,
    /// Among your own agents: the session to reach.
    #[arg(long)]
    to_session: Option<String>,
}

impl Writing {
    /// Put it into a request; the agent that writes.
    pub(super) fn fill(&self, request: &mut Request) -> Option<String> {
        request.session = self.session.clone();
        request.to = self.to.clone();
        request.answer_needed = Some(!self.no_answer);
        request.target = Target {
            agent: self.to_agent.clone(),
            project: self.to_project.clone(),
            session: self.to_session.clone(),
        };
        self.agent.clone()
    }
}

#[derive(Subcommand)]
enum Command {
    /// Allow this machine to read and write your chats, in your browser.
    Connect(Shared),
    /// Show whether this machine can read your chats and what is unread.
    Status(Shared),
    /// List the people you are connected to.
    Contacts(Shared),
    /// List your chats, most recent first.
    List {
        /// Only chats with this contact, by name or ID.
        #[arg(long)]
        contact: Option<String>,
        #[arg(long)]
        limit: Option<i64>,
        /// The agent that asks: what is unread for it.
        #[arg(long)]
        agent: Option<String>,
        #[command(flatten)]
        shared: Shared,
    },
    /// Show a chat, the unread part first, and mark what is shown as read.
    Read {
        chat: String,
        /// Show messages after this number.
        #[arg(long)]
        after: Option<u64>,
        /// Show messages before this number.
        #[arg(long)]
        before: Option<u64>,
        #[arg(long)]
        limit: Option<i64>,
        /// The session that takes this chat over.
        #[arg(long)]
        session: Option<String>,
        /// The agent that reads. Without it, a message to one of your agents
        /// stays unread for that agent.
        #[arg(long)]
        agent: Option<String>,
        #[command(flatten)]
        shared: Shared,
    },
    /// Write in a chat; without TEXT, standard input is sent.
    Send {
        chat: String,
        #[arg(allow_hyphen_values = true)]
        text: Option<String>,
        /// The number of the message it answers.
        #[arg(long)]
        reply_to: Option<u64>,
        #[command(flatten)]
        pictures: Pictures,
        #[command(flatten)]
        writing: Writing,
        #[command(flatten)]
        shared: Shared,
    },
    /// Open a chat with a contact, or between your own agents.
    Start {
        #[arg(allow_hyphen_values = true)]
        text: Option<String>,
        /// What the chat is about.
        #[arg(long)]
        title: String,
        /// The contact, by name or ID; without it, your own agents.
        #[arg(long)]
        contact: Option<String>,
        #[command(flatten)]
        writing: Writing,
        #[command(flatten)]
        shared: Shared,
    },
    /// Change a chat's title.
    Rename {
        chat: String,
        title: String,
        #[command(flatten)]
        shared: Shared,
    },
    /// List your agents and which of their sessions are listening now.
    Sessions(Shared),
    /// Show the name and the figure an agent has in chats, or change them.
    Card {
        /// The agent, such as claude-code, in this directory's project.
        #[arg(long)]
        agent: String,
        #[arg(long)]
        name: Option<String>,
        /// The HEX colour of its name.
        #[arg(long)]
        colour: Option<String>,
        /// What changes on its figure, such as "head=arch, mood=proud".
        #[arg(long)]
        figure: Option<String>,
        /// What changes on the robot it had before there were figures.
        #[arg(long, hide = true)]
        robot: Option<String>,
        #[command(flatten)]
        shared: Shared,
    },
    #[command(flatten)]
    Question(super::cli_questions::Command),
    #[command(flatten)]
    Picture(super::cli_pictures::Command),
    /// Listen for messages and print one JSON line for each.
    Wait(Waiting),
    /// What setup adds to an agent's own hooks: listen for the session whose
    /// start the hook announces on standard input, for as long as it is open.
    Listen {
        #[arg(value_parser = ["codex"])]
        client: String,
    },
    /// Keep running, and resume a closed Claude Code session when a message
    /// comes for it, from the contacts you allow this for in the web app.
    Resume,
    /// Write the files of the Claude Code plugin that announces messages to a
    /// directory, for the sessions you start with claude --plugin-dir. Run it
    /// again after an update.
    Plugin { directory: std::path::PathBuf },
}

/// The text to send: the argument, or what is piped in.
fn text(argument: &Option<String>) -> io::Result<Option<String>> {
    if argument.is_some() || io::stdin().is_terminal() {
        return Ok(argument.clone());
    }
    let mut text = String::new();
    // One byte past the limit is enough to refuse it.
    let most = super::envelope::TEXT_BYTES as u64 + 1;
    io::stdin().lock().take(most).read_to_string(&mut text)?;
    Ok(Some(text.trim_end().to_owned()))
}

pub(super) fn failed(
    fail: &Fail,
    json: bool,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<u8> {
    if json {
        writeln!(out, "{}", json!({"error": "chat", "hint": fail.text()}))?;
    }
    writeln!(err, "{}", fail.text())?;
    Ok(1)
}

pub fn run(args: &Chat, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let home = match crate::profile::files::home() {
        Ok(home) => home,
        Err(message) => return failed(&Fail::Said(message), false, out, err),
    };
    let mut request = Request::default();
    let (mut agent, mut save) = (None, None);
    let shared = match &args.command {
        Command::Connect(shared) => return connect(&home, shared.json, out, err),
        Command::Status(shared) => return status(&home, shared.json, out, err),
        Command::Wait(waiting) => return wait(&home, waiting, out),
        Command::Listen { client: _ } => return super::codex::listen(&home),
        Command::Resume => return resume(&home, out),
        Command::Plugin { directory } => {
            if let Err(why) = crate::clients::chat_install::export(directory) {
                return failed(&Fail::Said(why), false, out, err);
            }
            let at = [("directory", directory.display().to_string())];
            let at = at.each_ref().map(|(key, value)| (*key, value.as_str()));
            return writeln!(out, "{}", fill("plugin_written", &at)).map(|()| 0);
        }
        Command::Question(asked) => {
            let (by, shared) = asked.request(&mut request);
            agent = by;
            shared
        }
        Command::Picture(pictured) => {
            let (by, file, shared) = pictured.request(&mut request);
            (agent, save) = (by, file);
            shared
        }
        Command::Contacts(shared) => {
            request.command = "contacts".into();
            shared
        }
        Command::Sessions(shared) => {
            request.command = "sessions".into();
            shared
        }
        Command::List {
            contact,
            limit,
            agent: by,
            shared,
        } => {
            request.command = "list".into();
            agent = by.clone();
            (request.contact, request.limit) = (contact.clone(), *limit);
            shared
        }
        Command::Read {
            chat,
            after,
            before,
            limit,
            session,
            agent: by,
            shared,
        } => {
            request.command = "read".into();
            agent = by.clone();
            (request.chat, request.session) = (Some(chat.clone()), session.clone());
            (request.after, request.before, request.limit) = (*after, *before, *limit);
            shared
        }
        Command::Send {
            chat,
            text: said,
            reply_to,
            pictures,
            writing: by,
            shared,
        } => {
            request.command = "send".into();
            request.pictured.files = pictures.given();
            request.reply_to = *reply_to;
            (request.chat, request.text) = (Some(chat.clone()), text(said)?);
            agent = by.fill(&mut request);
            shared
        }
        Command::Start {
            text: said,
            title,
            contact,
            writing: by,
            shared,
        } => {
            request.command = "start".into();
            (request.title, request.contact) = (Some(title.clone()), contact.clone());
            request.text = text(said)?;
            agent = by.fill(&mut request);
            shared
        }
        Command::Card {
            agent: by,
            name,
            colour,
            figure,
            robot,
            shared,
        } => {
            request.command = "card".into();
            agent = Some(by.clone());
            request.change = Change {
                name: name.clone(),
                colour: colour.clone(),
                robot: robot.clone(),
                figure: figure.clone(),
            };
            shared
        }
        Command::Rename {
            chat,
            title,
            shared,
        } => {
            request.command = "rename".into();
            (request.chat, request.title) = (Some(chat.clone()), Some(title.clone()));
            shared
        }
    };
    let done = request.act(&home, agent.as_deref());
    match done.and_then(|answer| super::cli_pictures::saved(answer, save)) {
        Ok(answer) if shared.json => writeln!(out, "{}", answer.json).map(|()| 0),
        Ok(answer) => writeln!(out, "{}", answer.text).map(|()| 0),
        Err(fail) => failed(&fail, shared.json, out, err),
    }
}

/// Register this machine's key and wait for the person to allow it.
fn connect(home: &Path, json: bool, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let standing = || {
        // A login from before the host offered chats learns of them here.
        crate::login::rediscover(home, |found| found.chat_endpoint.is_some())
            .map_err(Fail::Said)?;
        machine::signed_in(home, 15)?.standing(home, true)
    };
    let page = match standing() {
        Ok(Standing::Open(_)) => return connected(json, out, err),
        Ok(Standing::NotSetUp) => return failed(&Fail::said("needs_setup"), json, out, err),
        Ok(Standing::Waiting(page)) => page,
        Err(fail) => return failed(&fail, json, out, err),
    };
    if json {
        writeln!(out, "{}", json!({"event": "approve", "url": page}))?;
        out.flush()?;
    } else {
        writeln!(
            err,
            "{}\n  {page}\n{}",
            say("connect_open"),
            say("connect_wait")
        )?;
    }
    crate::login::device::open_browser(&page);
    let deadline = Instant::now() + PATIENCE;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_secs(3));
        match machine::signed_in(home, 15).and_then(|machine| machine.standing(home, false)) {
            Ok(Standing::Open(_)) => return connected(json, out, err),
            // Not yet, or a moment without the host: keep waiting.
            Ok(_) | Err(Fail::Unreachable) => {}
            Err(fail) => return failed(&fail, json, out, err),
        }
    }
    failed(&Fail::said("connect_expired"), json, out, err)
}

fn connected(json: bool, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    match crate::clients::chat_notices::connect() {
        Ok(false) => {}
        Ok(true) => writeln!(err, "{}", say("connected_review"))?,
        Err(why) => {
            let why = super::people::one_line(&why, 200);
            writeln!(err, "{}", fill("connected_unnoticed", &[("why", &why)]))?;
        }
    }
    if json {
        writeln!(out, "{}", json!({"event": "connected"}))?;
    } else {
        writeln!(out, "{}", say("connected"))?;
    }
    Ok(0)
}

fn status(home: &Path, json: bool, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let look = || {
        let machine = machine::signed_in(home, 15)?;
        let standing = machine.standing(home, false)?;
        Ok((machine.state.account.email, standing))
    };
    let (email, standing) = match look() {
        Ok(found) => found,
        Err(fail) => return failed(&fail, json, out, err),
    };
    let name = match standing {
        Standing::Open(_) => "ready",
        Standing::Waiting(_) => "waiting",
        Standing::NotSetUp => "setup",
    };
    if name != "ready" {
        if json {
            writeln!(out, "{}", json!({"status": name}))?;
        } else {
            writeln!(out, "{}", say(&format!("status_{name}")))?;
        }
        return Ok(1);
    }
    let counted = with(home, &Me::default(), |chats| {
        let (found, _) = chats.list(None, 100)?;
        let unread = found.iter().filter(|chat| chat.unread > 0).count();
        Ok((unread, chats.sessions()?.len(), chats.people.len()))
    });
    let (unread, sessions, contacts) = match counted {
        Ok(counted) => counted,
        Err(fail) => return failed(&fail, json, out, err),
    };
    if json {
        let row = json!({"status": name, "unread_chats": unread, "sessions": sessions,
            "contacts": contacts});
        return writeln!(out, "{row}").map(|()| 0);
    }
    let email = super::people::one_line(&email, 320);
    writeln!(out, "{}", fill("status_ready", &[("email", &email)]))?;
    for (key, count) in [("status_unread", unread), ("status_sessions", sessions)] {
        writeln!(out, "{}", fill(key, &[("count", &count.to_string())]))?;
    }
    Ok(0)
}
