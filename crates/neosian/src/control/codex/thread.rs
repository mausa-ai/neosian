//! One session in Codex's terminal, as the page follows it.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use super::{asks, word};
use crate::chat::picture::FILE_BYTES;
use crate::control::session::{Ask, Prompt, Session, named};
use crate::store::time::Stamp;

/// What Codex's terminal says for the person when they begin a plan.
const BEGIN: &str = "Implement the plan.";

/// What Codex asks without waiting. The answer to it is a prompt of the person.
#[derive(Clone)]
pub enum Aside {
    /// Asked in a turn that may go on, and still open when it is over.
    Questions(Value),
    /// Asked after the turn: whether to begin with this.
    Plan(String),
}

/// Whether `codex queue` brought a prompt, as neosian's notices and other programs
/// do. The IDs it gives begin with the time, those of a window are random.
fn is_queued(id: Option<&str>) -> bool {
    id.and_then(|id| id.as_bytes().get(14)) == Some(&b'7')
}

/// What a step of the agent is: its name, what it is about, and what came of it.
fn step<'a>(one: &'a Value, folder: &Path) -> Option<(&'a str, String, String)> {
    match word(one, "type") {
        "commandExecution" => {
            let command = asks::bare(word(one, "command"));
            Some(("Shell", command, word(one, "aggregatedOutput").to_owned()))
        }
        "fileChange" => {
            let paths = asks::paths(&one["changes"], folder);
            Some(("Edit", paths, String::new()))
        }
        "mcpToolCall" => {
            let about = format!("{} {}", word(one, "server"), one["arguments"]);
            let parts = one["result"]["content"].as_array().into_iter().flatten();
            let output: Vec<&str> = parts.map(|part| word(part, "text")).collect();
            Some((word(one, "tool"), about, output.join("\n")))
        }
        "webSearch" => Some(("Search", word(one, "query").to_owned(), String::new())),
        "imageView" => {
            let path = named(word(one, "path"), folder);
            Some(("View", path, String::new()))
        }
        _ => None,
    }
}

/// The pictures that a step gave the agent, as base64. Of a file it opened Codex says only
/// the name, so that very file is read.
fn pictures(one: &Value) -> Vec<String> {
    let parts = one["result"]["content"].as_array().into_iter().flatten();
    let given = parts.filter(|part| word(part, "type") == "image");
    let given = given.filter_map(|part| part["data"].as_str().map(str::to_owned));
    let opened = (word(one, "type") == "imageView").then(|| word(one, "path"));
    given
        .chain(opened.and_then(|path| file(Path::new(path))))
        .collect()
}

fn file(path: &Path) -> Option<String> {
    let about = std::fs::metadata(path).ok()?;
    let fits = about.is_file() && about.len() <= FILE_BYTES;
    let file = fits.then(|| std::fs::read(path).ok()).flatten()?;
    Some(STANDARD.encode(file))
}

/// What a question of Codex is called on the page.
pub fn key(id: &Value) -> String {
    format!(
        "codex-{}",
        id.as_str().map_or_else(|| id.to_string(), str::to_owned)
    )
}

/// What a person gives Codex: words, and the files of pictures.
pub fn input(text: &str, pictures: &[String]) -> Value {
    let text = json!({"type": "text", "text": text});
    let shown = pictures
        .iter()
        .map(|path| json!({"type": "localImage", "path": path}));
    [text].into_iter().chain(shown).collect()
}

/// What a person wrote, or what came from elsewhere.
fn prompt(one: &Value) -> (String, &'static str) {
    let parts = one["content"].as_array().into_iter().flatten();
    let from = if is_queued(one["clientId"].as_str()) {
        "other"
    } else {
        "terminal"
    };
    (parts.map(|part| word(part, "text")).collect(), from)
}

/// The turns that were over when this joined, as the page tells of what was before.
fn earlier(turns: &[Value], folder: &Path) -> Vec<Value> {
    let parts = turns.iter().flat_map(|turn| {
        let at = turn["startedAt"].as_i64();
        let at = at.and_then(|at| at.checked_mul(1_000_000));
        let at = at.map(|at| Stamp::from_micros(at).z());
        let items = turn["items"].as_array().into_iter().flatten();
        items.filter_map(move |one| match word(one, "type") {
            "userMessage" => {
                let (text, from) = prompt(one);
                Some(json!({"at": at, "from": from, "text": text}))
            }
            "agentMessage" => Some(json!({"at": at, "from": "agent", "text": word(one, "text")})),
            _ => step(one, folder).map(|(tool, detail, output)| {
                let ok = one["status"].as_str().is_none_or(|one| one == "completed");
                json!({"at": at, "tool": tool, "detail": detail, "output": output, "ok": ok})
            }),
        })
    });
    parts.collect()
}

pub struct Thread {
    pub session: Session,
    pub folder: PathBuf,
    pub model: String,
    pub turn: Option<String>,
    /// A turn was asked for and has not begun.
    pub starting: bool,
    pub joined: bool,
    /// The terminal shows another one now.
    pub left: bool,
    /// The page's prompts that wait for the turn to end.
    pub later: VecDeque<Prompt>,
    plan: Option<String>,
    /// What stands on the page now, by the ID it was asked with.
    open: Option<(String, Aside)>,
    /// What was sent for an answer: it is not said twice.
    sent: Option<String>,
    last: String,
}

impl Thread {
    pub fn new(session: Session, folder: PathBuf) -> Self {
        Self {
            session,
            folder,
            model: String::new(),
            turn: None,
            starting: false,
            joined: false,
            left: false,
            later: VecDeque::new(),
            plan: None,
            open: None,
            sent: None,
            last: String::new(),
        }
    }

    pub const fn is_busy(&self) -> bool {
        self.starting || self.turn.is_some()
    }

    /// How thread `id` is given `prompt` in the middle of its turn, if the person wants that
    /// and one runs.
    pub fn takes(&self, id: &str, prompt: &Prompt) -> Option<Value> {
        let turn = self.turn.as_ref().filter(|_| prompt.now)?;
        let input = input(&prompt.text, &prompt.pictures);
        Some(
            json!({"threadId": id, "input": input, "expectedTurnId": turn,
            "clientUserMessageId": prompt.id}),
        )
    }

    /// Whether this is the last turn that Codex told of.
    pub fn knows(&self, turn: &str) -> bool {
        self.last == turn
    }

    /// Codex tells of a session only who joined it. What it did before is told now,
    /// if it was since `since`.
    pub fn join(&mut self, found: &Value, since: i64) {
        self.joined = true;
        let turns = found["thread"]["turns"].as_array();
        let turns = turns.map_or(&[][..], Vec::as_slice);
        // Its first turn is told as it goes, unless it was over before.
        let told = |turn: &Value| {
            word(turn, "status") == "inProgress"
                || turn["startedAt"].as_i64().is_some_and(|at| at >= since)
        };
        let news = turns.last().filter(|turn| told(turn));
        let old = &turns[..turns.len() - usize::from(news.is_some())];
        self.session.before(&earlier(old, &self.folder));
        word(found, "model").clone_into(&mut self.model);
        self.session.model(&self.model);
        let Some(last) = news.filter(|last| self.last != word(last, "id")) else {
            if !turns.is_empty() {
                self.turn = None;
            }
            return;
        };
        let runs = word(last, "status") == "inProgress";
        self.begin(word(last, "id"));
        for one in last["items"].as_array().into_iter().flatten() {
            self.item(one, false);
            if one["type"] == "agentMessage" {
                self.session.text(word(one, "id"), word(one, "text"));
            }
            if !runs || one["status"] != "inProgress" {
                self.item(one, true);
            }
        }
        if !runs {
            self.end(
                word(last, "status") == "interrupted",
                last["error"]["message"].as_str(),
            );
        }
    }

    pub fn begin(&mut self, turn: &str) {
        self.starting = false;
        self.turn = Some(turn.into());
        turn.clone_into(&mut self.last);
        self.plan = None;
        self.settle();
        self.session.begin();
    }

    /// The person answered at the terminal, or went on without an answer.
    fn settle(&mut self) {
        if let Some((id, _)) = self.open.take() {
            self.session.answered(&id, None);
        }
    }

    pub fn end(&mut self, stopped: bool, failed: Option<&str>) {
        self.turn = None;
        self.sent = None;
        if stopped {
            (self.plan, self.open) = (None, None);
        }
        let kept = self.open.as_ref().map(|(id, _)| id.as_str());
        self.session.end(stopped, failed, kept);
        if let Some((id, aside)) = self.open.take() {
            self.ask(id, aside);
        }
    }

    pub fn item(&mut self, one: &Value, ended: bool) {
        let id = word(one, "id");
        let kind = word(one, "type");
        if let Some((tool, about, output)) = step(one, &self.folder) {
            if ended {
                let status = one["status"].as_str();
                for data in pictures(one) {
                    self.session.looked(id, &data);
                }
                self.session
                    .done(id, status.is_none_or(|one| one == "completed"), &output);
            } else {
                self.session.tool(id, tool, &about);
            }
        }
        match kind {
            "userMessage" if !ended => {
                let (text, from) = prompt(one);
                if self.sent.as_ref() == Some(&text) {
                    self.sent = None;
                } else {
                    self.session.said(one["clientId"].as_str(), &text, from);
                    self.settle();
                }
            }
            "plan" if ended => self.plan = Some(word(one, "text").into()),
            "agentMessage" if ended => {
                let questions = one["questions"].as_array().filter(|all| !all.is_empty());
                if questions.is_some() {
                    self.ask(id.into(), Aside::Questions(one["questions"].clone()));
                }
            }
            _ => {}
        }
    }

    /// A turn can end with a plan, which the terminal then asks to begin.
    pub fn ask_plan(&mut self) {
        if let Some(plan) = self.plan.take() {
            self.ask(format!("plan-{}", self.last), Aside::Plan(plan));
        }
    }

    fn ask(&mut self, id: String, aside: Aside) {
        let ask = match &aside {
            Aside::Questions(all) => {
                let each = all.as_array().into_iter().flatten().map(|one| {
                    let options = one["options"].as_array().into_iter().flatten();
                    let options: Vec<_> = options.map(|label| json!({"label": label})).collect();
                    json!({"question": one["title"], "options": options, "multiSelect": false})
                });
                Ask {
                    tool: "Question".into(),
                    questions: Some(each.collect()),
                    ..Ask::default()
                }
            }
            Aside::Plan(text) => Ask {
                tool: "Plan".into(),
                detail: text.clone(),
                plan: true,
                ..Ask::default()
            },
        };
        self.settle();
        self.session.ask(&id, &ask);
        self.open = Some((id, aside));
    }

    /// The person answered such a question: this goes to Codex as their prompt. A no
    /// sends nothing.
    pub fn follow(
        &mut self,
        id: &str,
        allow: bool,
        answers: Option<&BTreeMap<String, String>>,
    ) -> Option<(Aside, String)> {
        let (_, aside) = self.open.take_if(|(open, _)| open == id)?;
        self.session.answered(id, Some((allow, answers)));
        let text = match &aside {
            Aside::Plan(_) if allow => BEGIN.to_owned(),
            Aside::Plan(_) => return None,
            Aside::Questions(_) => {
                let all: Vec<&str> = answers?.values().map(String::as_str).collect();
                all.join("\n")
            }
        };
        self.sent = Some(text.clone());
        Some((aside, text))
    }
}

#[cfg(test)]
mod tests {
    use super::{Session, Thread, Value, json};
    use crate::testing::Scratch;
    use std::path::Path;

    #[test]
    fn what_codex_looked_at_goes_along_with_its_step() {
        let folder = Scratch::new("codex-looked");
        let shot = folder.path().join("shot.png");
        folder.plant("shot.png", "abc");
        let (session, _say, heard) = Session::alone();
        let mut thread = Thread::new(session, folder.path().to_owned());
        let parts = json!([{"type": "text", "text": "Shot"}, {"type": "image", "data": "BBBB"}]);
        let tool = json!({"type": "mcpToolCall", "id": "1", "server": "browser", "tool": "shot",
            "arguments": {}, "status": "completed", "result": {"content": parts}});
        let view = |id: &str, path: &Path| json!({"type": "imageView", "id": id, "path": path});
        let gone = folder.path().join("gone.png");
        for one in [
            &tool,
            &view("2", &shot),
            &view("3", &gone),
            &view("4", folder.path()),
        ] {
            thread.item(one, false);
            thread.item(one, true);
        }
        let all: Vec<Value> = heard
            .try_iter()
            .map(|line| serde_json::from_str(&line).unwrap())
            .collect();
        let seen: Vec<_> = all.iter().filter(|one| one["kind"] == "picture").collect();
        assert_eq!(seen.len(), 2);
        assert_eq!(
            (&seen[0]["of"], &seen[0]["data"]),
            (&json!("1"), &json!("BBBB"))
        );
        assert_eq!(
            (&seen[1]["of"], &seen[1]["data"]),
            (&json!("2"), &json!("YWJj"))
        );
        let steps = all.iter().filter(|one| one["kind"] == "tool");
        let steps: Vec<_> = steps.map(|one| one["detail"].as_str().unwrap()).collect();
        assert_eq!(&steps[1..2], ["shot.png"]);
        // The step ends all the same when its file cannot be read.
        assert_eq!(all.iter().filter(|one| one["kind"] == "done").count(), 4);
    }
}
