//! Questions on the command line: `neosian chat ask` and the rest as an agent
//! uses them, and `neosian questions` and `neosian answer` for a person.

use std::io::{self, Write};
use std::path::Path;

use clap::{Args, Subcommand};
use serde_json::json;

use super::act::Request;
use super::act_questions::Asking;
use super::asking::{Open, Reply};
use super::cli::{Shared, Writing, failed};
use super::host::{Fail, Result};
use super::question::{By, Via};
use super::service::with;
use super::session::Me;
use super::show_questions;
use super::words::{fill, say};
use crate::look::when::Clock;
use crate::look::{Mark, page};
use crate::store::time::Stamp;

/// How much of a message's ID a person types.
const SHOWN: usize = 8;
const LEAST: usize = 4;
/// The column of the dates; `yesterday 09:00` is the widest.
const DATES: usize = 15;

/// Which question, and who says so.
#[derive(Args)]
pub(super) struct Which {
    chat: String,
    /// The number of the question in its chat.
    question: u64,
    /// The agent that writes, as the other side sees it.
    #[arg(long)]
    agent: Option<String>,
    /// The session answers should come back to.
    #[arg(long)]
    session: Option<String>,
}

#[derive(Subcommand)]
pub(super) enum Command {
    /// Ask one agent a question with two to four answers to choose from.
    Ask {
        chat: String,
        #[arg(allow_hyphen_values = true)]
        text: String,
        /// An answer to choose, and after " | " what it means; twice or more.
        #[arg(long = "option", required = true)]
        options: Vec<String>,
        /// The number of the option you would take.
        #[arg(long)]
        recommend: Option<u64>,
        /// The number of the message whose agent is asked.
        #[arg(long)]
        reply_to: Option<u64>,
        #[command(flatten)]
        writing: Writing,
        #[command(flatten)]
        shared: Shared,
    },
    /// Put a choice to your user, as a card in the web app, and go on meanwhile.
    Choice {
        #[arg(allow_hyphen_values = true)]
        text: String,
        /// An option to choose, and after " | " what it means; twice or more.
        #[arg(long = "option", required = true)]
        options: Vec<String>,
        /// The number of the option you would take, and go on with.
        #[arg(long)]
        recommend: Option<u64>,
        /// Wait with this part instead of going on with that option.
        #[arg(long)]
        wait: bool,
        /// A picture of each option, in the same order: its path, " | " and
        /// what is on it.
        #[arg(long = "picture")]
        pictures: Vec<String>,
        /// The session that asks, and hears the answer.
        #[arg(long)]
        session: String,
        /// The agent that asks.
        #[arg(long)]
        agent: Option<String>,
        #[command(flatten)]
        shared: Shared,
    },
    /// Answer a question with one of its options or in your own words.
    Answer {
        #[command(flatten)]
        which: Which,
        #[arg(allow_hyphen_values = true)]
        text: Option<String>,
        /// The number of the option.
        #[arg(long)]
        option: Option<u64>,
        /// Your user decided it, and you pass it on.
        #[arg(long)]
        by_user: bool,
        #[command(flatten)]
        shared: Shared,
    },
    /// Say that you ask your user before you answer.
    PassOn {
        #[command(flatten)]
        which: Which,
        #[command(flatten)]
        shared: Shared,
    },
    /// Say that you need no answer to your question any more.
    TakeBack {
        #[command(flatten)]
        which: Which,
        #[command(flatten)]
        shared: Shared,
    },
    /// List the open questions that wait for an agent, and those it asked.
    Questions {
        /// The agent that asks, such as claude-code; without it, all of yours.
        #[arg(long)]
        agent: Option<String>,
        #[command(flatten)]
        shared: Shared,
    },
}

impl Command {
    /// Fill in the request; the agent that makes it, and how to answer.
    pub(super) fn request(&self, request: &mut Request) -> (Option<String>, &Shared) {
        let mut about = |command: &str, which: &Which| {
            request.command = command.into();
            request.chat = Some(which.chat.clone());
            request.session = which.session.clone();
            request.asking.question = Some(which.question);
            which.agent.clone()
        };
        match self {
            Self::Ask {
                chat,
                text,
                options,
                recommend,
                reply_to,
                writing,
                shared,
            } => {
                request.command = "ask".into();
                (request.chat, request.text) = (Some(chat.clone()), Some(text.clone()));
                request.reply_to = *reply_to;
                request.asking = Asking {
                    options: options.clone(),
                    recommended: *recommend,
                    ..Asking::default()
                };
                (writing.fill(request), shared)
            }
            Self::Choice {
                text,
                options,
                recommend,
                wait,
                pictures,
                session,
                agent,
                shared,
            } => {
                request.command = "choice".into();
                (request.text, request.session) = (Some(text.clone()), Some(session.clone()));
                request.asking = Asking {
                    options: options.clone(),
                    recommended: *recommend,
                    go_on: wait.then_some(false),
                    ..Asking::default()
                };
                request.pictured.files = pictures.clone();
                (agent.clone(), shared)
            }
            Self::Answer {
                which,
                text,
                option,
                by_user,
                shared,
            } => {
                let agent = about("answer", which);
                request.text = text.clone();
                (request.asking.option, request.asking.by_user) = (*option, *by_user);
                (agent, shared)
            }
            Self::PassOn { which, shared } => (about("pass_on", which), shared),
            Self::TakeBack { which, shared } => (about("take_back", which), shared),
            Self::Questions { agent, shared } => {
                request.command = "questions".into();
                (agent.clone(), shared)
            }
        }
    }
}

/// List what your agents are asked and what they asked.
#[derive(Args)]
pub struct Questions {
    #[command(flatten)]
    shared: Shared,
}

/// Answer a question that waits, in place of your agent.
#[derive(Args)]
pub struct Answer {
    /// The name that neosian questions shows, such as 7c2e91aa.
    question: String,
    /// The number of an option, or an answer in your own words.
    #[arg(allow_hyphen_values = true)]
    answer: Vec<String>,
    #[command(flatten)]
    shared: Shared,
}

fn handle(one: &Open) -> &str {
    let id = one.message.id.as_deref().unwrap_or_default();
    id.get(..SHOWN).unwrap_or(id)
}

fn when(clock: &Clock, at: &str) -> String {
    Stamp::parse(at).map_or_else(|_| "-".into(), |at| clock.say(at))
}

/// One question for a person: when and who, what is asked, and its name.
fn entry(view: &mut crate::look::View<impl Write>, one: &Open, clock: &Clock) -> io::Result<()> {
    let who = fill("asks_line", &[("who", &show_questions::asker(one))]);
    view.entry(&when(clock, &one.message.at), false, DATES, &who)?;
    let asked = one.message.question.as_ref().map(|asked| asked.written());
    view.whole(&asked.or(one.message.text.clone()).unwrap_or_default())?;
    let passed = one.message.state.as_ref();
    let passed = passed.and_then(|state| state.passed_at.as_deref());
    let person = super::show::named(one.name.as_deref());
    let theirs = one.message.from.is_some() || one.contact.is_none();
    let about = match (passed, theirs, &one.contact) {
        (Some(at), true, _) => fill("asked_you_line", &[("at", &when(clock, at))]),
        (Some(at), false, _) => fill(
            "asked_them_line",
            &[("name", &person), ("at", &when(clock, at))],
        ),
        (None, _, Some(_)) => fill("chat_with", &[("name", &person)]),
        (None, _, None) => say("own_agents_line"),
    };
    view.about(2, &about, handle(one))
}

pub fn questions(args: &Questions, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let found = match home().and_then(|home| with(&home, &Me::default(), |all| all.questions())) {
        Ok(found) => found,
        Err(fail) => return failed(&fail, args.shared.json, out, err),
    };
    if args.shared.json {
        return writeln!(out, "{}", json!(found)).map(|()| 0);
    }
    let (clock, mut view) = (Clock::here(), page(out));
    if found.waiting.is_empty() && found.asked.is_empty() {
        view.line(&say("no_questions"))?;
        return Ok(0);
    }
    for (key, list) in [
        ("questions_waiting", &found.waiting),
        ("questions_asked", &found.asked),
    ] {
        if !list.is_empty() {
            view.step(&say(key))?;
        }
        for (at, one) in list.iter().enumerate() {
            if at > 0 {
                view.gap()?;
            }
            entry(&mut view, one, &clock)?;
        }
    }
    if let Some(first) = found.waiting.first() {
        view.foot(&fill("answer_hint", &[("question", handle(first))]))?;
    }
    Ok(0)
}

fn home() -> Result<std::path::PathBuf> {
    crate::profile::files::home().map_err(Fail::Said)
}

/// The one question whose name starts like this.
fn named(waiting: Vec<Open>, name: &str) -> Result<Open> {
    let name = name.trim().to_ascii_lowercase();
    let words = [("name", name.as_str())];
    let known = name.len() >= LEAST && name.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    let fits = |one: &Open| {
        let id = one.message.id.as_deref();
        known && id.is_some_and(|id| id.starts_with(&name))
    };
    let mut found = waiting.into_iter().filter(fits);
    match (found.next(), found.next()) {
        (Some(one), None) => Ok(one),
        (Some(_), Some(_)) => Err(Fail::Said(fill("many_questions", &words))),
        _ => Err(Fail::Said(fill("no_question", &words))),
    }
}

/// The answer of the person at this terminal, and what it answers.
fn give(home: &Path, args: &Answer) -> Result<(Open, Option<(u64, String)>)> {
    let words = args.answer.join(" ");
    let words = words.trim();
    with(home, &Me::default(), |chats| {
        let one = named(chats.questions()?.waiting, &args.question)?;
        if words.is_empty() {
            return Ok((one, None));
        }
        let option = words
            .parse()
            .ok()
            .filter(|_| one.message.question.is_some());
        let reply = Reply {
            option,
            text: option.is_none().then_some(words),
            by: By::Human,
            via: Via::Terminal,
        };
        let sent = chats.answer(&chats.chat(&one.chat)?, one.message.seq, &reply)?;
        let asked = one.message.question.as_ref();
        let label = option.and_then(|number| Some(asked?.option(number).ok()?.1.to_owned()));
        let given = label.unwrap_or_else(|| words.to_owned());
        Ok((one, Some((sent.seq, given))))
    })
}

pub fn answer(args: &Answer, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    // What an agent runs is not its person's word.
    let given = match crate::clients::agent::asks() || crate::harness::is_child() {
        true => Err(Fail::said("answer_by_agent")),
        false => home().and_then(|home| give(&home, args)),
    };
    let (one, sent) = match given {
        Ok(given) => given,
        Err(fail) => return failed(&fail, args.shared.json, out, err),
    };
    if args.shared.json {
        let seq = sent.as_ref().map(|(seq, _)| seq);
        let row = json!({"chat": one.chat, "question": one.message.seq, "seq": seq});
        return writeln!(out, "{row}").map(|()| 0);
    }
    let mut view = page(out);
    match sent {
        Some((_, given)) => {
            let who = show_questions::asker(&one);
            let words = [("answer", given.as_str()), ("who", &who)];
            view.mark(Mark::Ok, &fill("given", &words))?;
        }
        None => {
            entry(&mut view, &one, &Clock::here())?;
            view.foot(&fill("answer_hint", &[("question", handle(&one))]))?;
        }
    }
    Ok(0)
}
