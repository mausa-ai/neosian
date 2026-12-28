//! A board as text for an agent, and as JSON. Titles and texts stand behind
//! the mark of a chat's messages, so none of it looks like neosian's own.

use serde_json::{Value, json};

use super::board::{Board, Decision, Ended, State, Task, Who};
use super::boards::{Held, Listed, short};
use super::service::Chat;
use super::show::{at, called, named, quoted};
use super::words::board::{fill, say};

/// How much of what is finished is shown.
const LATEST: usize = 8;

/// Who has a task: of the agent that reads, this session or another one.
pub fn holder(one: &Who, me: &Who, chat: &Chat) -> String {
    let other = me.card.is_some() && one.agent(me) && !one.same(me);
    match other {
        true => say("other_session"),
        false => who(one, Some(me), chat),
    }
}

/// Who did something, for `me`; a contact's name for their agent stands in
/// quotation marks, as in a chat.
pub fn who(one: &Who, me: Option<&Who>, chat: &Chat) -> String {
    let person = || named(chat.name.as_deref());
    match (&one.name, one.mine) {
        _ if me.is_some_and(|me| me.card.is_some() && one.agent(me)) => say("you"),
        (_, true) if one.human => say("of_user"),
        (_, false) if one.human => person(),
        (Some(name), mine) => called(name, !mine),
        (None, true) => say("an_agent"),
        (None, false) => fill("their_agent", &[("name", &person())]),
    }
}

pub fn listed(one: &Listed) -> Value {
    json!({"board": one.chat.id, "title": one.chat.title, "contact": one.chat.contact,
        "name": one.chat.name, "chat": one.chat.of, "goes_on": one.goes_on,
        "projects": one.projects, "last_at": one.chat.last_at})
}

pub fn held(one: &Held) -> Value {
    let mut found = json!(one.board);
    found["board"] = json!(one.chat.id);
    found["title"] = json!(one.chat.title);
    found["contact"] = json!(one.chat.contact);
    found["name"] = json!(one.chat.name);
    found["chat"] = json!(one.chat.of);
    found["tasks"] = one.board.tasks.iter().map(|task| row(one, task)).collect();
    found
}

/// Whether a time is left out: the other side sees that something waits, and
/// not for how long.
pub fn untimed(one: &Held, task: &Task) -> bool {
    one.chat.contact.is_some() && one.board.waits(task)
}

/// One task as JSON.
pub fn row(one: &Held, task: &Task) -> Value {
    let mut row = json!(task);
    if untimed(one, task) {
        row["since"] = Value::Null;
        if row["sign"].is_object() {
            row["sign"]["at"] = Value::Null;
        }
    }
    row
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
        let new = one.goes_on.as_deref().map(short);
        let words = [
            ("board", short(&one.chat.id)),
            ("with", &with),
            ("projects", &projects),
            ("new", new.unwrap_or_default()),
        ];
        let key = new.map_or("board_line", |_| "board_went_on");
        format!("{}\n{}", fill(key, &words), title(&one.chat))
    });
    lines.collect::<Vec<_>>().join("\n")
}

struct Page<'a> {
    board: &'a Board,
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
            // The other side sees that something waits, and not for how long.
            (State::Held, Some(one), _)
                if self.chat.contact.is_some() && self.board.waits(task) =>
            {
                let who = holder(one, self.me, self.chat);
                fill("task_waits", &[name, ("who", &who)])
            }
            (State::Held, Some(one), _) => {
                let since = at(task.since.as_deref().unwrap_or_default());
                let who = holder(one, self.me, self.chat);
                let sign = at(task.sign.as_ref().map_or("", |sign| &sign.at));
                let words = [name, ("who", &who), ("sign", &sign), ("at", &since)];
                fill("task_held", &words)
            }
            (State::Done, _, Some(Ended { merged, at, by, .. })) => {
                let (at, who) = since(at, by);
                let key = if *merged { "task_merged" } else { "task_done" };
                fill(key, &[name, ("who", &who), ("at", &at)])
            }
            (State::Dropped, _, Some(Ended { at, by, .. })) => {
                let (at, who) = since(at, by);
                fill("task_dropped", &[name, ("who", &who), ("at", &at)])
            }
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
        if let Some(before) = self
            .board
            .tasks
            .iter()
            .find(|one| task.after.as_ref() == Some(&one.id))
            && (task.state == State::Free || task.is_open() && (whole || before.is_open()))
        {
            let key = match before.state {
                State::Done => "after_done",
                State::Dropped => "after_dropped",
                _ => "after_open",
            };
            lines.extend([
                fill(key, &[("task", short(&before.id))]),
                quoted(&before.title),
            ]);
        }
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
        if let Some(one) = &task.link {
            if whole {
                lines.push(fill("link", &[("link", &one.address)]));
            }
            if let Some(when) = one.merged.as_ref().filter(|_| task.is_open()) {
                lines.push(fill("is_merged", &[("at", &at(when))]));
            } else if one.finishes && whole && task.is_open() {
                lines.push(say("will_finish"));
            }
        }
        lines
    }

    fn decision(&self, one: &Decision) -> Vec<String> {
        let person = Who {
            human: true,
            ..one.by.clone()
        };
        let words = [
            ("who", &*self.who(&one.by)),
            ("person", &self.who(&person)),
            ("at", &at(&one.at)),
        ];
        let key = if one.is_told() { "told" } else { "decided" };
        vec![fill(key, &words), quoted(&one.text)]
    }
}

pub fn task(held: &Held, task: &Task, me: &Who) -> String {
    let (board, chat) = (&held.board, &held.chat);
    Page { board, me, chat }.task(task, true).join("\n")
}

/// The board as a list, or `whole` with everything that there is to read.
pub fn board(held: &Held, me: &Who, whole: bool) -> String {
    let (chat, board) = (&held.chat, &held.board);
    let page = Page { board, me, chat };
    let name = named(chat.name.as_deref());
    let words = [
        ("board", short(&chat.id)),
        ("name", &name),
        ("chat", chat.of.as_deref().unwrap_or("-")),
    ];
    let key = chat.contact.as_ref().map_or("board_own", |_| "board_with");
    let mut parts = vec![format!("{}\n{}", fill(key, &words), title(chat))];
    if let Some(new) = &held.goes_on {
        parts.push(fill("went_on", &[("board", short(new))]));
    }
    if let Some(one) = &board.brought {
        let words = [
            ("who", &*page.who(&one.by)),
            ("at", &at(&one.at)),
            ("left", &one.left.to_string()),
        ];
        parts.push(fill("brought", &words));
    }
    if let Some(goal) = &board.goal {
        let words = [("who", &*page.who(&goal.by)), ("at", &at(&goal.at))];
        parts.push(format!(
            "{}\n{}",
            fill("goal_line", &words),
            quoted(&goal.text)
        ));
    }
    let open = board.tasks.iter().filter(|task| task.is_open());
    let (waiting, rest): (Vec<&Task>, Vec<&Task>) = open.partition(|task| board.waits(task));
    let (free, work) = rest.into_iter().partition(|task| task.state == State::Free);
    let sections: [(&str, Vec<&Task>); 3] = [("free", free), ("work", work), ("waits", waiting)];
    if sections.iter().all(|(_, tasks)| tasks.is_empty()) {
        parts.push(say("none_open"));
    }
    for (key, tasks) in sections {
        if !tasks.is_empty() {
            let lines = tasks.into_iter().flat_map(|task| page.task(task, whole));
            let lines: Vec<String> = lines.collect();
            parts.push(format!("{}\n{}", say(key), lines.join("\n")));
        }
    }
    let mut ended: Vec<(&str, Vec<String>)> = Vec::new();
    for task in &board.tasks {
        if let Some(end) = task.ended.as_ref().filter(|_| !task.is_open()) {
            ended.push((&end.at, page.task(task, whole)));
        }
    }
    for one in &board.decisions {
        ended.push((&one.at, page.decision(one)));
    }
    ended.sort_by(|one, other| other.0.cmp(one.0));
    let most = if whole { ended.len() } else { LATEST };
    let older = ended.len().saturating_sub(most);
    if !ended.is_empty() {
        let latest = ended.into_iter().take(most);
        let mut lines = vec![say("finished")];
        lines.extend(latest.flat_map(|(_, lines)| lines));
        if older > 0 {
            lines.push(fill("more_finished", &[("count", &older.to_string())]));
        }
        parts.push(lines.join("\n"));
    }
    parts.join("\n\n")
}
