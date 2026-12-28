//! A board: every reader folds its entries, in their order, into the same tasks
//! and decisions. Nothing on a board is overwritten, so what somebody said
//! stays theirs. The web app folds the same way; both are held to
//! `board-examples.json`.

use serde::Serialize;
use serde_json::{Map, Value};

use super::people::{one_line, plain};

pub const TITLE_CHARS: usize = 200;
/// What a task waits for, and what an agent says about its work.
pub const LINE_CHARS: usize = 300;
/// A task's note, a goal and a decision.
pub const TEXT_CHARS: usize = 2_000;
pub const LINK_CHARS: usize = 500;

/// Who wrote an entry, as its message shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Who {
    /// The reader's own side.
    pub mine: bool,
    pub card: Option<String>,
    pub name: Option<String>,
    /// A person, in the browser.
    pub human: bool,
}

/// One verified entry.
pub struct Entry {
    pub id: String,
    pub at: String,
    pub who: Who,
    pub said: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Goal {
    pub text: String,
    pub at: String,
    pub by: Who,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Free,
    Held,
    Done,
    Dropped,
}

/// The last sign of work, and what the agent said with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Sign {
    pub text: Option<String>,
    pub at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Ended {
    pub text: Option<String>,
    /// By its pull request, as the writer's machine saw it.
    pub merged: bool,
    pub at: String,
    pub by: Who,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Link {
    pub address: String,
    /// It is a pull request, and the task is done once that is merged.
    pub finishes: bool,
    pub by: Who,
    /// When somebody saw that it is merged.
    pub merged: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Task {
    /// The entry that made it.
    pub id: String,
    pub title: String,
    pub note: Option<String>,
    pub link: Option<Link>,
    pub at: String,
    pub by: Who,
    pub state: State,
    pub holder: Option<Who>,
    /// The entry that gave it to its holder; whoever takes it over names it.
    pub claim: Option<String>,
    /// When that was.
    pub since: Option<String>,
    /// What it waits for, in words.
    pub waits: Option<String>,
    /// The task it comes after; while that one is open, this one waits.
    pub after: Option<String>,
    pub sign: Option<Sign>,
    pub ended: Option<Ended>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Decision {
    pub id: String,
    pub text: String,
    /// A person decided, as whoever wrote it says.
    pub human: bool,
    pub at: String,
    pub by: Who,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Board {
    pub goal: Option<Goal>,
    pub tasks: Vec<Task>,
    pub decisions: Vec<Decision>,
}

impl Who {
    /// One agent is its card. Without one, on both sides, it is its side.
    pub fn same(&self, other: &Self) -> bool {
        self.mine == other.mine && self.human == other.human && self.card == other.card
    }
}

fn line(said: &Map<String, Value>, key: &str, most: usize) -> Option<String> {
    let text = one_line(said.get(key)?.as_str()?, most);
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Text of several lines, without control characters.
fn text(said: &Map<String, Value>, key: &str) -> Option<String> {
    let text = said.get(key)?.as_str()?.replace("\r\n", "\n");
    let lines: Vec<String> = text.split('\n').map(plain).collect();
    let text: String = lines.join("\n").trim().chars().take(TEXT_CHARS).collect();
    (!text.is_empty()).then_some(text)
}

/// An address to open: nothing else than https, and nothing invisible in it.
pub fn link(text: &str) -> Option<String> {
    let rest = text.strip_prefix("https://")?;
    let sound = !rest.is_empty() && text.len() <= LINK_CHARS;
    (sound && rest.bytes().all(|byte| byte.is_ascii_graphic())).then(|| text.to_owned())
}

fn link_in(entry: &Entry) -> Option<Link> {
    Some(Link {
        address: link(entry.said.get("link")?.as_str()?)?,
        finishes: yes(&entry.said, "finishes"),
        by: entry.who.clone(),
        merged: None,
    })
}

fn id_in(said: &Map<String, Value>, key: &str) -> Option<String> {
    let id = uuid::Uuid::try_parse(said.get(key)?.as_str()?).ok()?;
    Some(id.to_string())
}

fn yes(said: &Map<String, Value>, key: &str) -> bool {
    said.get(key) == Some(&Value::Bool(true))
}

impl Task {
    fn give(&mut self, entry: &Entry) {
        self.state = State::Held;
        self.holder = Some(entry.who.clone());
        self.claim = Some(entry.id.clone());
        self.since = Some(entry.at.clone());
        self.ended = None;
        self.works(entry, None);
    }

    fn works(&mut self, entry: &Entry, text: Option<String>) {
        self.waits = None;
        self.sign = Some(Sign {
            text,
            at: entry.at.clone(),
        });
    }

    fn free(&mut self) {
        self.state = State::Free;
        (self.holder, self.claim) = (None, None);
        (self.since, self.waits) = (None, None);
        self.ended = None;
    }

    fn end(&mut self, entry: &Entry, text: Option<String>, merged: bool) {
        self.state = State::Done;
        self.waits = None;
        self.ended = Some(Ended {
            text,
            merged,
            at: entry.at.clone(),
            by: entry.who.clone(),
        });
    }

    /// Somebody saw that the pull request is merged. One subject can take
    /// several, so that alone does not finish the task.
    fn merge(&mut self, entry: &Entry) {
        let address = entry.said.get("link").and_then(Value::as_str);
        let open = self.is_open();
        let link = self.link.as_mut();
        let Some(link) = link.filter(|link| Some(link.address.as_str()) == address) else {
            return;
        };
        if link.merged.is_none() {
            link.merged = Some(entry.at.clone());
            if link.finishes && open {
                self.end(entry, None, true);
            }
        }
    }

    pub fn is_open(&self) -> bool {
        matches!(self.state, State::Free | State::Held)
    }

    fn take(&mut self, entry: &Entry) {
        let over = id_in(&entry.said, "over");
        let holds = |holder: &Who| holder.same(&entry.who);
        match self.state {
            State::Free => self.give(entry),
            // Taken again by whoever holds it: a sign of work.
            State::Held if self.holder.as_ref().is_some_and(holds) => self.works(entry, None),
            State::Held if over.is_some() && over == self.claim => self.give(entry),
            _ => {}
        }
    }

    fn after_in(&self, said: &Map<String, Value>) -> Option<String> {
        id_in(said, "after").filter(|id| *id != self.id)
    }

    fn change(&mut self, entry: &Entry) {
        let said = &entry.said;
        let held = self.state == State::Held;
        // Of its own work each side speaks for itself.
        let own = held
            && self
                .holder
                .as_ref()
                .is_some_and(|one| one.mine == entry.who.mine);
        match said.get("do").and_then(Value::as_str) {
            Some("take") => self.take(entry),
            Some("back") if held => self.free(),
            Some("sign") if own => self.works(entry, line(said, "text", LINE_CHARS)),
            Some("wait") if own => {
                let (words, after) = (line(said, "text", LINE_CHARS), self.after_in(said));
                if words.is_some() || after.is_some() {
                    self.works(entry, None);
                    self.waits = words;
                    self.after = after.or(self.after.take());
                }
            }
            Some("done") if self.is_open() => self.end(entry, text(said, "text"), false),
            Some("merged") => self.merge(entry),
            Some("open") if !self.is_open() => self.free(),
            Some("drop") => self.state = State::Dropped,
            Some("edit") => {
                self.title = line(said, "title", TITLE_CHARS).unwrap_or(self.title.clone());
                if said.contains_key("note") {
                    self.note = text(said, "note");
                }
                if said.contains_key("link") {
                    self.link = link_in(entry);
                }
                if said.contains_key("after") {
                    self.after = self.after_in(said);
                }
            }
            _ => {}
        }
    }
}

impl Board {
    /// The open task that `task` waits for.
    pub fn before(&self, task: &Task) -> Option<&Task> {
        let after = task.after.as_ref()?;
        self.tasks
            .iter()
            .find(|one| one.id == *after && one.is_open())
    }

    pub fn waits(&self, task: &Task) -> bool {
        task.is_open() && (task.waits.is_some() || self.before(task).is_some())
    }

    fn add(&mut self, entry: &Entry) {
        let (said, by) = (&entry.said, entry.who.clone());
        let (id, at) = (entry.id.clone(), entry.at.clone());
        match said.get("do").and_then(Value::as_str) {
            Some("goal") => {
                if let Some(text) = text(said, "text") {
                    self.goal = Some(Goal { text, at, by });
                }
            }
            Some("task") => {
                let Some(title) = line(said, "title", TITLE_CHARS) else {
                    return;
                };
                let mut task = Task {
                    id,
                    title,
                    note: text(said, "note"),
                    link: link_in(entry),
                    at,
                    by,
                    state: State::Free,
                    holder: None,
                    claim: None,
                    since: None,
                    waits: None,
                    after: id_in(said, "after"),
                    sign: None,
                    ended: None,
                };
                if yes(said, "take") {
                    task.give(entry);
                }
                self.tasks.push(task);
            }
            Some("decision") => {
                if let Some(text) = text(said, "text") {
                    self.decisions.push(Decision {
                        id,
                        text,
                        human: said.get("by").and_then(Value::as_str) == Some("human"),
                        at,
                        by,
                    });
                }
            }
            _ => {
                let task = id_in(said, "task");
                let mut tasks = self.tasks.iter_mut();
                if let Some(task) = tasks.find(|one| Some(&one.id) == task.as_ref()) {
                    task.change(entry);
                }
            }
        }
    }
}

/// What the entries come to. One that fits nowhere changes nothing.
pub fn fold(entries: &[Entry]) -> Board {
    let mut board = Board::default();
    for entry in entries {
        board.add(entry);
    }
    board
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_examples_fold_as_the_web_app_folds_them() {
        let all: Value = serde_json::from_str(include_str!("board-examples.json")).unwrap();
        let who = |one: &Value| Who {
            mine: one["mine"] == true,
            card: one["card"].as_str().map(str::to_owned),
            name: one["name"].as_str().map(str::to_owned),
            human: one["human"] == true,
        };
        for example in all.as_array().unwrap() {
            let entries: Vec<Entry> = example["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|one| Entry {
                    id: one["id"].as_str().unwrap().into(),
                    at: one["at"].as_str().unwrap().into(),
                    who: who(&all_who(&all, &one["who"])),
                    said: one["entry"].as_object().unwrap().clone(),
                })
                .collect();
            let found = serde_json::to_value(fold(&entries)).unwrap();
            assert_eq!(found, example["board"], "{}", example["name"]);
        }
    }

    /// The writers stand once at the first example.
    fn all_who(all: &Value, name: &Value) -> Value {
        all[0]["people"][name.as_str().unwrap()].clone()
    }
}
