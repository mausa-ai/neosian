//! A board as text for an agent, and as JSON. Titles and texts stand behind
//! the mark of a chat's messages, so none of it looks like neosian's own.

use serde_json::{Value, json};

use super::board::{Decision, Ended, State, Task, Who};
use super::boards::{Held, Listed, short};
use super::service::Chat;
use super::show::{at, called, named, quoted};
use super::words::board::{fill, say};

/// How much of what is finished is shown.
const LATEST: usize = 8;

/// Who did something, for `me`; a contact's name for their agent stands in
/// quotation marks, as in a chat.
pub fn who(one: &Who, me: Option<&Who>, chat: &Chat) -> String {
    let person = || named(chat.name.as_deref());
    match (&one.name, one.mine) {
        _ if me.is_some_and(|me| me.card.is_some() && one.same(me)) => say("you"),
        (_, true) if one.human => say("of_user"),
        (_, false) if one.human => person(),
        (Some(name), mine) => called(name, !mine),
        (None, true) => say("an_agent"),
        (None, false) => fill("their_agent", &[("name", &person())]),
    }
}

pub fn listed(one: &Listed) -> Value {
    json!({"board": one.chat.id, "title": one.chat.title, "contact": one.chat.contact,
        "name": one.chat.name, "projects": one.projects, "last_at": one.chat.last_at})
}

pub fn held(one: &Held) -> Value {
    let mut found = json!(one.board);
    found["board"] = json!(one.chat.id);
    found["title"] = json!(one.chat.title);
    found["contact"] = json!(one.chat.contact);
    found["name"] = json!(one.chat.name);
    found
}

fn title(chat: &Chat) -> String {
    quoted(chat.title.as_deref().unwrap_or("-"))
}

pub fn boards(found: &[Listed]) -> String {
    if found.is_empty() {
        return say("no_boards");
    }
    let lines = found.iter().map(|one| {
        let with = match one.chat.contact {
            Some(_) => fill(
                "with_contact",
                &[("name", &named(one.chat.name.as_deref()))],
            ),
            None => say("with_own"),
        };
        let projects = match one.projects.is_empty() {
            true => say("in_no_project"),
            false => one.projects.join(", "),
        };
        let words = [
            ("board", short(&one.chat.id)),
            ("with", &with),
            ("projects", &projects),
        ];
        format!("{}\n{}", fill("board_line", &words), title(&one.chat))
    });
    lines.collect::<Vec<_>>().join("\n")
}

struct Page<'a> {
    me: &'a Who,
    chat: &'a Chat,
}

impl Page<'_> {
    fn who(&self, one: &Who) -> String {
        who(one, Some(self.me), self.chat)
    }

    /// The line above a task, by what became of it.
    fn head(&self, task: &Task) -> String {
        let name = ("task", short(&task.id));
        let since = |when: &str, who: &Who| (at(when), self.who(who));
        match (task.state, &task.holder, &task.ended) {
            (State::Held, Some(holder), _) => {
                let (since, who) = since(task.since.as_deref().unwrap_or_default(), holder);
                let sign = at(task.sign.as_ref().map_or("", |sign| &sign.at));
                let words = [name, ("who", &who), ("sign", &sign), ("at", &since)];
                fill("task_held", &words)
            }
            (State::Done, _, Some(Ended { merged, at, by, .. })) => {
                let (at, who) = since(at, by);
                let key = if *merged { "task_merged" } else { "task_done" };
                fill(key, &[name, ("who", &who), ("at", &at)])
            }
            (State::Dropped, ..) => fill("task_dropped", &[name]),
            _ => {
                let (at, who) = since(&task.at, &task.by);
                fill("task_free", &[name, ("who", &who), ("at", &at)])
            }
        }
    }

    /// A task in the list, or `whole` with what there is to know of it.
    fn task(&self, task: &Task, whole: bool) -> Vec<String> {
        let mut lines = vec![self.head(task), quoted(&task.title)];
        let ended = task.ended.as_ref().and_then(|ended| ended.text.as_ref());
        let sign = task.sign.as_ref().and_then(|sign| sign.text.as_ref());
        for (key, text) in [
            ("note", task.note.as_ref().filter(|_| whole)),
            ("last_said", sign.filter(|_| task.state == State::Held)),
            ("waits_for", task.waits.as_ref()),
            ("result", ended),
        ] {
            if let Some(text) = text {
                lines.extend([say(key), quoted(text)]);
            }
        }
        if let Some(link) = task.link.as_ref().filter(|_| whole) {
            lines.push(fill("link", &[("link", link)]));
        }
        lines
    }

    fn decision(&self, one: &Decision) -> Vec<String> {
        let decider = Who {
            human: one.human || one.by.human,
            ..one.by.clone()
        };
        let words = [("who", &*self.who(&decider)), ("at", &at(&one.at))];
        vec![fill("decided", &words), quoted(&one.text)]
    }
}

pub fn task(task: &Task, me: &Who, chat: &Chat) -> String {
    Page { me, chat }.task(task, true).join("\n")
}

pub fn board(held: &Held, me: &Who) -> String {
    let (chat, board) = (&held.chat, &held.board);
    let page = Page { me, chat };
    let mut parts = vec![match chat.contact {
        None => fill(
            "board_own",
            &[("project", chat.title.as_deref().unwrap_or("-"))],
        ),
        Some(_) => {
            let name = named(chat.name.as_deref());
            let words = [("board", short(&chat.id)), ("name", &name)];
            format!("{}\n{}", fill("board_with", &words), title(chat))
        }
    }];
    if let Some(goal) = &board.goal {
        let words = [("who", &*page.who(&goal.by)), ("at", &at(&goal.at))];
        parts.push(format!(
            "{}\n{}",
            fill("goal_line", &words),
            quoted(&goal.text)
        ));
    }
    let open = |wanted: fn(&Task) -> bool| -> Vec<&Task> {
        board.tasks.iter().filter(|task| wanted(task)).collect()
    };
    let sections = [
        ("free", open(|one| one.state == State::Free)),
        (
            "work",
            open(|one| one.state == State::Held && one.waits.is_none()),
        ),
        ("waits", open(|one| one.waits.is_some())),
    ];
    if sections.iter().all(|(_, tasks)| tasks.is_empty()) {
        parts.push(say("none_open"));
    }
    for (key, tasks) in sections {
        if !tasks.is_empty() {
            let lines = tasks.into_iter().flat_map(|task| page.task(task, false));
            let lines: Vec<String> = lines.collect();
            parts.push(format!("{}\n{}", say(key), lines.join("\n")));
        }
    }
    let mut ended: Vec<(&str, Vec<String>)> = Vec::new();
    for task in &board.tasks {
        if let (State::Done, Some(end)) = (task.state, &task.ended) {
            ended.push((&end.at, page.task(task, false)));
        }
    }
    for one in &board.decisions {
        ended.push((&one.at, page.decision(one)));
    }
    ended.sort_by(|one, other| other.0.cmp(one.0));
    let older = ended.len().saturating_sub(LATEST);
    if !ended.is_empty() {
        let latest = ended.into_iter().take(LATEST);
        let mut lines = vec![say("finished")];
        lines.extend(latest.flat_map(|(_, lines)| lines));
        if older > 0 {
            lines.push(fill("more_finished", &[("count", &older.to_string())]));
        }
        parts.push(lines.join("\n"));
    }
    parts.join("\n\n")
}
