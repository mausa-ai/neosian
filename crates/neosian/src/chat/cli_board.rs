//! `neosian board`: the boards of a project for a person at a terminal. Agents write
//! on it with the tool, and people in the web app.

use std::io::{self, Write};

use clap::Args;
use serde_json::json;

use super::board::{State, Task, Who};
use super::boards::{Held, find_task, short};
use super::cli::{Shared, failed};
use super::host::{Fail, Result};
use super::service::with;
use super::session::Me;
use super::show::named;
use super::show_board::{held, row, untimed, who};
use super::words::board::{fill, say};
use crate::look::when::Clock;
use crate::look::{View, page};
use crate::store::time::Stamp;

/// The column of the dates; `yesterday 09:00` is the widest.
const DATES: usize = 15;
/// How much of what is finished is shown.
const LATEST: usize = 5;
/// How many boards of other projects are named.
const OTHERS: usize = 5;

/// Show what your agents plan, do and decided together.
#[derive(Args)]
pub struct Board {
    /// One task in full, by the name the board shows, such as 7c2e91aa.
    task: Option<String>,
    /// The project, by its directory name; without it, the one here.
    #[arg(long)]
    project: Option<String>,
    /// One board by its title or ID, also one that is not used here.
    #[arg(long, conflicts_with = "project")]
    board: Option<String>,
    #[command(flatten)]
    shared: Shared,
}

struct Page<'a, W: Write> {
    view: View<W>,
    clock: Clock,
    held: &'a Held,
}

/// Every board that the project uses, with the project's name, or the one asked
/// for, and what the other ones are called.
fn find(args: &Board) -> Result<(String, Vec<Held>, Vec<String>)> {
    let home = crate::profile::files::home().map_err(Fail::Said)?;
    let mut me = Me::here(None, None);
    me.project = args.project.clone().or(me.project);
    with(&home, &me, |chats| {
        if let Some(wanted) = &args.board {
            let held = chats.hold(chats.find_board(wanted)?)?;
            return Ok((String::new(), vec![held], Vec::new()));
        }
        let project = me.project.clone();
        let project = project.ok_or_else(|| Fail::Said(say("no_project")))?;
        let all = chats.boards()?;
        let (here, other): (Vec<_>, Vec<_>) = all.into_iter().partition(|one| one.here(&project));
        let other = other.into_iter().filter(|one| one.goes_on.is_none());
        let other = other.filter_map(|one| one.chat.title).collect();
        let held: Result<Vec<Held>> = here.into_iter().map(|one| chats.hold(one)).collect();
        Ok((project, held?, other))
    })
}

impl<W: Write> Page<'_, W> {
    fn who(&self, one: &Who) -> String {
        if one.human && one.mine {
            return say("you");
        }
        who(one, None, &self.held.chat)
    }

    fn when(&self, at: &str) -> String {
        Stamp::parse(at).map_or_else(|_| "-".into(), |at| self.clock.say(at))
    }

    fn row(&mut self, at: &str, text: &str, about: &str, name: &str) -> io::Result<()> {
        let when = self.when(at);
        self.view.entry(&when, false, DATES, text)?;
        self.view.about(DATES + 4, about, name)
    }

    /// When something last happened to a task, and what there is to say.
    fn task(&mut self, task: &Task) -> io::Result<()> {
        let holder = task.holder.as_ref().map(|one| self.who(one));
        let holder = holder.unwrap_or_default();
        let sign = task.sign.as_ref().map(|sign| sign.at.as_str());
        let before = self.held.board.before(task);
        let waits = before.map(|one| &one.title).or(task.waits.as_ref());
        let (at, about) = match (&task.state, &task.ended, waits) {
            (State::Done | State::Dropped, Some(end), _) => {
                let key = match task.state {
                    State::Dropped => "dropped_by",
                    _ if end.merged => "merged_by",
                    _ => "finished_by",
                };
                (&*end.at, fill(key, &[("who", &self.who(&end.by))]))
            }
            (State::Held, _, Some(what)) => {
                let words = [("who", &*holder), ("what", what)];
                (sign.unwrap_or(&task.at), fill("waits_on", &words))
            }
            (State::Free, _, Some(what)) => (&*task.at, fill("waits_free", &[("what", what)])),
            (State::Held, ..) => (
                sign.unwrap_or(&task.at),
                fill("held_by", &[("who", &holder)]),
            ),
            _ => (
                &*task.at,
                fill("written_by", &[("who", &self.who(&task.by))]),
            ),
        };
        let at = if untimed(self.held, task) { "" } else { at };
        self.row(at, &task.title, &about, short(&task.id))
    }

    fn step(&mut self, key: &str, tasks: &[&Task]) -> io::Result<()> {
        if tasks.is_empty() {
            return Ok(());
        }
        self.view.step(say(key).trim_end_matches(':'))?;
        tasks.iter().try_for_each(|task| self.task(task))
    }

    fn board(&mut self) -> io::Result<()> {
        let (chat, board) = (&self.held.chat, &self.held.board);
        let title = chat.title.as_deref().unwrap_or("-");
        let name = named(chat.name.as_deref());
        let head = match chat.contact {
            Some(_) => fill("page_with", &[("title", title), ("name", &name)]),
            None => fill("page_own", &[("title", title)]),
        };
        self.view.line(&head)?;
        if let Some(one) = &board.brought {
            let (who, at) = (self.who(&one.by), self.when(&one.at));
            let words = [("who", &*who), ("at", &at), ("left", &one.left.to_string())];
            self.view.quiet(2, &fill("brought", &words))?;
        }
        if let Some(goal) = &board.goal {
            let words = [("who", &*self.who(&goal.by)), ("at", &self.when(&goal.at))];
            self.view.whole(&goal.text)?;
            self.view.quiet(2, &fill("set_by", &words))?;
        }
        let some = |wanted: &dyn Fn(&Task) -> bool| -> Vec<&Task> {
            board.tasks.iter().filter(|task| wanted(task)).collect()
        };
        let ready = |task: &Task, state| task.state == state && !board.waits(task);
        let free = some(&|task| ready(task, State::Free));
        let work = some(&|task| ready(task, State::Held));
        let waits = some(&|task| board.waits(task));
        if free.is_empty() && work.is_empty() && waits.is_empty() {
            self.view.quiet(0, &say("none_open"))?;
        }
        self.step("free", &free)?;
        self.step("work", &work)?;
        self.step("waits", &waits)?;
        let ended = |task: &&Task| task.ended.as_ref().map(|end| end.at.clone());
        let mut done = some(&|task| !task.is_open());
        done.sort_by_key(|task| std::cmp::Reverse(ended(task)));
        done.truncate(LATEST);
        if done.is_empty() && board.decisions.is_empty() {
            return Ok(());
        }
        self.view.step(say("finished").trim_end_matches(':'))?;
        done.iter().try_for_each(|task| self.task(task))?;
        for one in board.decisions.iter().rev().take(LATEST) {
            let person = Who {
                human: true,
                ..one.by.clone()
            };
            let words = [("who", &*self.who(&one.by)), ("person", &self.who(&person))];
            let key = if one.is_told() {
                "told_by"
            } else {
                "decided_by"
            };
            let about = fill(key, &words);
            self.row(&one.at, &one.text, &about, "")?;
        }
        Ok(())
    }

    fn one(&mut self, task: &Task) -> io::Result<()> {
        self.task(task)?;
        let sign = task.sign.as_ref().and_then(|sign| sign.text.as_ref());
        let ended = task.ended.as_ref().and_then(|end| end.text.as_ref());
        for (key, text) in [
            ("note", task.note.as_ref()),
            ("last_said", sign),
            ("result", ended),
        ] {
            if let Some(text) = text {
                self.view.quiet(2, say(key).trim())?;
                self.view.whole(text)?;
            }
        }
        let Some(link) = &task.link else {
            return Ok(());
        };
        self.view.command(2, &link.address)?;
        match link.merged.as_ref().filter(|_| task.is_open()) {
            Some(at) => {
                let words = fill("is_merged", &[("at", &self.when(at))]);
                self.view.quiet(2, words.trim())
            }
            None => Ok(()),
        }
    }
}

fn show(
    args: &Board,
    (project, boards, other): &(String, Vec<Held>, Vec<String>),
    out: &mut impl Write,
) -> io::Result<Option<Fail>> {
    if let Some(wanted) = &args.task {
        let (board, at) = match find_task(boards, wanted) {
            Ok(found) => found,
            Err(fail) => return Ok(Some(fail)),
        };
        let held = &boards[board];
        let task = &held.board.tasks[at];
        if args.shared.json {
            let row = json!({"board": held.chat.id, "task": row(held, task)});
            return writeln!(out, "{row}").map(|()| None);
        }
        let (view, clock) = (page(out), Clock::here());
        return Page { view, clock, held }.one(task).map(|()| None);
    }
    if args.shared.json {
        let rows: Vec<_> = boards.iter().map(held).collect();
        return writeln!(out, "{}", json!({"boards": rows})).map(|()| None);
    }
    let mut first = None;
    for (at, held) in boards.iter().enumerate() {
        if at > 0 {
            writeln!(out)?;
        }
        let (view, clock) = (page(&mut *out), Clock::here());
        Page { view, clock, held }.board()?;
        first = first.or(held.board.tasks.first());
    }
    if boards.is_empty() {
        let words = [("project", project.as_str())];
        page(&mut *out).line(&fill("empty_page", &words))?;
    }
    let mut feet = Vec::new();
    if let Some(task) = first {
        feet.push(fill("task_hint", &[("task", short(&task.id))]));
    }
    if !other.is_empty() {
        let some: Vec<&str> = other.iter().take(OTHERS).map(String::as_str).collect();
        let key = match other.len() > OTHERS {
            true => "more_boards",
            false => "other_boards",
        };
        feet.push(fill(key, &[("names", &some.join(", "))]));
    }
    if !feet.is_empty() {
        writeln!(out)?;
        page(out).quiet(0, &feet.join("\n"))?;
    }
    Ok(None)
}

pub fn run(args: &Board, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let fail = match find(args) {
        Ok(found) => match show(args, &found, out)? {
            None => return Ok(0),
            Some(fail) => fail,
        },
        Err(fail) => fail,
    };
    failed(&fail, args.shared.json, out, err)
}
