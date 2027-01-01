//! What an open session did, for as long as it is open: numbered, shortened and
//! only in memory. A page asks for what came after the last it has.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use super::given::{MOST, Saved};
use super::sealed::length;
use crate::chat::crypto::{b64, random, sha256};
use crate::chat::people::one_line;
use crate::store::time::Stamp;

/// How much of a detail or an output the page shows.
const SHOWN: usize = 6_000;
/// A prompt as long as the page takes one.
pub const PROMPT: usize = 20_000;
const EVENTS: usize = 5_000;
const BYTES: usize = 4 * 1024 * 1024;
/// One event, and all of one answer, as they are inside a frame, sealed. The host takes
/// 131,072 characters of the one and frames of 256 KiB.
const ONE: usize = 131_072;
const ANSWER: usize = 200_000;
const MANY: usize = 1_000;
const KINDS: [&str; 12] = [
    "model", "said", "now", "refused", "start", "text", "tool", "done", "ask", "answered", "end",
    "closed",
];
/// How long an agent may take to begin what it was given. Then it gets the next one too, and
/// keeps both in an order of its own.
const BEGINS: Duration = Duration::from_secs(10);

pub struct Kept {
    /// New with each start and each time it is turned on, so a page never mixes two of
    /// them and nothing signed for one counts in another.
    pub run: String,
    folder: String,
    /// What chats call the session, where this computer has them: under that
    /// name the page finds what its agent showed.
    pub session: Option<String>,
    events: VecDeque<String>,
    /// The number of the oldest event still here, counted from 1.
    first: u64,
    bytes: usize,
    model: Option<String>,
    working: bool,
    /// The prompt that the agent was given and has not begun.
    handed: Option<(String, Instant)>,
    /// Whether its field is free, of an agent for which neosian types there.
    field: Option<bool>,
    /// The agent's own name for the session, when it came later than the session.
    pub native: Option<(String, Instant)>,
    /// A prompt waits only because of what is in the agent's field at the terminal.
    pub held: bool,
    asked_at: String,
    asks: Vec<Open>,
    /// What the person sent and this has taken.
    sent: HashSet<String>,
    /// Prompts with files that the agent has not repeated yet: the person's own words, and
    /// what the page shows of the files. The agent was given their paths instead.
    gave: HashMap<String, (String, Value)>,
    /// The pictures that some of the events name.
    pub looked: Looked,
    doing: Doing,
}

/// A question that is open.
struct Open {
    id: String,
    /// The hash of the event as every page gets it. An answer names it, so that nobody
    /// between can put another question on the page than the agent asked.
    of: String,
    /// The page has answered it.
    answered: bool,
    /// The page could not show it whole.
    long: bool,
    /// The agent wants to know something instead of to do something.
    question: bool,
}

/// What a page gets: the events after number `after`.
#[derive(Debug, PartialEq)]
pub struct Given {
    pub first: u64,
    pub after: u64,
    pub events: Vec<String>,
}

fn now() -> String {
    Stamp::now().z()
}

fn cut(text: &str, longest: usize) -> Option<String> {
    let (at, _) = text.char_indices().nth(longest)?;
    Some(format!("{}\n…", &text[..at]))
}

fn shorten(event: &mut Map<String, Value>, longest: usize) {
    for value in event.values_mut() {
        if let Some(short) = value.as_str().and_then(|text| cut(text, longest)) {
            *value = json!(short);
        }
    }
}

/// Its length inside a frame, once it is sealed, with its quotes and a comma.
fn weight(event: &str) -> usize {
    length(event.len()) + 3
}

/// Whether a question says what it is about.
fn says(event: &Map<String, Value>) -> bool {
    let word = |key: &&str| event.get(*key).and_then(Value::as_str);
    let mut all = ["detail", "before", "change", "more"]
        .iter()
        .filter_map(word);
    all.any(|text| !text.trim().is_empty()) || event.get("questions").is_some_and(Value::is_array)
}

/// The event as it is given out. A question is given whole, because its exact
/// words decide; one that does not fit or has none says so, as does one of which its
/// agent did not know all, and cannot be allowed there.
fn written(event: &mut Map<String, Value>) -> String {
    let asks = event["kind"] == "ask";
    event.insert("at".into(), json!(now()));
    if asks {
        let part = event.get("long") == Some(&json!(true)) || !says(event);
        event.insert("long".into(), json!(part));
    } else if event["kind"] == "said" {
        shorten(event, PROMPT);
    } else {
        shorten(event, SHOWN);
    }
    let whole = Value::Object(event.clone()).to_string();
    if weight(&whole) <= ONE {
        return whole;
    }
    shorten(event, SHOWN / 4);
    for value in event.values_mut().filter(|value| value.is_array()) {
        *value = Value::Null;
    }
    if asks {
        event.insert("long".into(), json!(true));
    }
    let short = Value::Object(event.clone()).to_string();
    if weight(&short) <= ONE {
        return short;
    }
    fit(event);
    Value::Object(event.clone()).to_string()
}

/// Leave out what makes an event too heavy, whatever it is: many keys, or
/// something nested. What names the event comes first and always fits, since
/// its texts are short by now. One that did not fit would hold up all after it.
fn fit(event: &mut Map<String, Value>) {
    let mut left = ONE;
    let (first, rest): (Vec<_>, Vec<_>) = std::mem::take(event)
        .into_iter()
        .partition(|(key, _)| ["kind", "at", "id", "long"].contains(&&**key));
    for (key, value) in first.into_iter().chain(rest) {
        // Its own braces weigh as much as the comma and more.
        let alone = json!({ &*key: value });
        let weight = weight(&alone.to_string());
        if weight <= left {
            left -= weight;
            event.insert(key, value);
        }
    }
}

impl Kept {
    pub fn new(folder: &str) -> Self {
        Self {
            run: hex(&random::<16>()),
            folder: folder.into(),
            session: None,
            events: VecDeque::new(),
            first: 1,
            bytes: 0,
            model: None,
            working: false,
            handed: None,
            field: None,
            native: None,
            held: false,
            asked_at: now(),
            asks: vec![],
            sent: HashSet::new(),
            gave: HashMap::new(),
            looked: Looked::default(),
            doing: Doing::default(),
        }
    }

    /// What it does now, for a page that may see what the agent does.
    pub fn doing(&self) -> Option<&str> {
        self.doing.said()
    }

    /// One line of the session's plugin.
    pub fn take(&mut self, line: &str) {
        let Ok(Value::Object(mut event)) = serde_json::from_str(line) else {
            return;
        };
        if let (Some("before"), Some(Value::Array(all))) =
            (event.get("kind").and_then(Value::as_str), event.get("all"))
        {
            return self.begins_with(all);
        }
        if event.get("kind").is_some_and(|kind| kind == "picture") {
            return self.looked.take(&event);
        }
        let word = |key: &str| event.get(key).and_then(Value::as_str);
        match word("kind") {
            Some("field") => {
                self.field = event.get("free").and_then(Value::as_bool);
                return;
            }
            Some("native") => {
                self.native = word("id").map(|id| (id.to_owned(), Instant::now()));
                return;
            }
            _ => {}
        }
        let Some(kind) = word("kind").filter(|kind| KINDS.contains(kind)) else {
            return;
        };
        self.doing.hear(kind, &event);
        match kind {
            "model" => self.model = word("model").map(|name| name.chars().take(100).collect()),
            "said" => {
                let given = word("id").and_then(|id| self.gave.remove(id));
                if word("from") != Some("other") {
                    self.asked_at = now();
                }
                event.remove("files");
                let with = event.remove("with");
                let files = match given {
                    Some((text, files)) => {
                        event.insert("text".into(), json!(text));
                        Some(files)
                    }
                    None => with.and_then(|with| self.attached(&with)),
                };
                event.extend(files.map(|all| ("files".into(), all)));
            }
            "start" => {
                self.working = true;
                self.handed = None;
            }
            "refused" => {
                let id = word("id");
                self.handed.take_if(|(one, _)| id == Some(&**one));
            }
            "end" | "closed" => {
                self.working = false;
                self.handed = None;
                self.asks.clear();
                self.looked.end();
            }
            "done" => {
                let looked = word("id").and_then(|id| self.looked.of(id));
                event.remove("pictures");
                event.extend(looked.map(|all| ("pictures".into(), all)));
            }
            "ask" => match word("id") {
                Some(id) => {
                    let id = id.to_owned();
                    let question = event.get("questions").is_some_and(Value::is_array);
                    // One that is asked again comes instead of the one before.
                    let before = word("instead").unwrap_or_default().to_owned();
                    self.asks.retain(|open| open.id != before && open.id != id);
                    let text = written(&mut event);
                    self.asks.push(Open {
                        id,
                        of: b64(&sha256(text.as_bytes())),
                        answered: false,
                        long: event["long"] == true,
                        question,
                    });
                    return self.keep(text);
                }
                None => return,
            },
            "answered" => {
                let id = word("id").unwrap_or_default().to_owned();
                self.asks.retain(|open| open.id != id);
            }
            _ => {}
        }
        let text = written(&mut event);
        self.keep(text);
    }

    fn keep(&mut self, event: String) {
        self.bytes += event.len();
        self.events.push_back(event);
        while self.events.len() > EVENTS || self.bytes > BYTES {
            let Some(gone) = self.events.pop_front() else {
                return;
            };
            self.bytes -= gone.len();
            self.first += 1;
        }
    }

    /// Pages read it anew from the beginning.
    pub fn begin_again(&mut self) {
        self.run = hex(&random::<16>());
    }

    /// Whether the agent has something to do, or to wait for.
    pub fn is_busy(&self) -> bool {
        let begins = |(_, since): &(_, Instant)| since.elapsed() < BEGINS;
        self.working
            || !self.asks.is_empty()
            || self.field == Some(false)
            || self.handed.as_ref().is_some_and(begins)
    }

    /// Whether a prompt can go into the work that runs. Typed, it would only wait there.
    pub fn takes_now(&self) -> bool {
        self.field.is_none()
    }

    /// Whether what `waits` does so for the field alone. A person who is away cannot see why.
    pub fn hold(&mut self, waits: bool) {
        let rests = !self.working && self.asks.is_empty();
        self.held = waits && rests && self.field == Some(false);
    }

    /// The agent gets prompt `id` and begins with it.
    pub fn handed(&mut self, id: &str) {
        self.handed = Some((id.into(), Instant::now()));
    }

    /// Prompt `id` waits until the agent is free. The page shows it as not sent. Returns
    /// the number of the event that says so.
    pub fn waits(&mut self, id: &str, text: &str, files: &Value) -> u64 {
        self.asked_at = now();
        let said = json!({"kind": "said", "id": id, "text": text, "from": "remote", "later": true,
            "files": files});
        if let Value::Object(mut event) = said {
            let text = written(&mut event);
            self.keep(text);
        }
        self.first + self.events.len() as u64 - 1
    }

    /// Whether a page that comes now still reads event `number`.
    pub fn has(&self, number: u64) -> bool {
        number >= self.first
    }

    /// Whether this was not sent before: sent twice, it counts once.
    pub fn is_new(&mut self, id: &str) -> bool {
        self.sent.insert(id.into())
    }

    /// The agent gets prompt `id` with files. A page shows the pictures among them.
    pub fn gives(&mut self, id: String, text: String, saved: Vec<Saved>) {
        let files = saved.into_iter().map(|one| {
            let mut file = json!({"name": one.name, "bytes": one.data.len()});
            if let Some(picture) = self.looked.keep(one.data) {
                file["picture"] = picture;
            }
            file
        });
        let files = files.collect();
        self.gave.insert(id, (text, files));
    }

    /// What came with a prompt from elsewhere, as far as the agent hands it out. `with`
    /// names it, and the pictures of it came before.
    fn attached(&mut self, with: &Value) -> Option<Value> {
        let all = with.as_array()?.iter().take(MOST).map(|one| {
            let word = |key: &str| one[key].as_str();
            let mut file = json!({"name": one_line(word("name").unwrap_or_default(), 100)});
            let picture = word("of").and_then(|of| self.looked.of(of));
            if let Some(picture) = picture.as_ref().and_then(|all| all.get(0)) {
                file["picture"] = picture.clone();
            }
            file
        });
        let all: Vec<_> = all.collect();
        (!all.is_empty()).then_some(Value::Array(all))
    }

    /// Take the page's answer to a question that is open and that it has not
    /// answered, if the page showed that very one. What it could not show whole it may
    /// refuse and not allow. Says whether the agent wanted to know something.
    pub fn answer(&mut self, id: &str, of: &str, allow: bool) -> Option<bool> {
        let open = self.asks.iter_mut().find(|open| open.id == id)?;
        if open.of != of || open.answered || (allow && open.long) {
            return None;
        }
        open.answered = true;
        Some(open.question)
    }

    /// What the list of sessions shows of this one.
    pub fn shown(&self) -> Value {
        let state = match (self.asks.is_empty(), self.working) {
            (false, _) => "waiting",
            (true, true) => "working",
            (true, false) => "ready",
        };
        // `files` says that prompts can come with them, `back` that one which waits can be
        // taken back, and `now` that it can go into the work too. `held` is why one waits.
        let mut about = json!({"folder": self.folder, "model": self.model, "files": true,
            "back": true, "now": self.takes_now()});
        if self.held {
            about["held"] = json!(true);
        }
        if let Some(session) = &self.session {
            about["session"] = json!(session);
        }
        json!({"state": state, "asked_at": self.asked_at, "about": about.to_string()})
    }

    /// What a page has not seen: at once when it knows another start, else none
    /// while there is nothing new. The rest of a long answer comes with the next.
    pub fn after(&self, run: Option<&str>, after: u64) -> Option<Given> {
        let known = run == Some(&self.run);
        let from = if known { after } else { 0 }.max(self.first - 1);
        let skip = usize::try_from(from - (self.first - 1)).unwrap_or(usize::MAX);
        if known && skip >= self.events.len() {
            return None;
        }
        let mut left = ANSWER;
        let fits = |event: &&String| {
            let weight = weight(event);
            let fits = weight <= left;
            left = left.saturating_sub(weight);
            fits
        };
        let events = self.events.iter().skip(skip).take(MANY).take_while(fits);
        Some(Given {
            first: self.first,
            after: from,
            events: events.cloned().collect(),
        })
    }

    /// Nothing new, said to a page that waited long enough.
    pub fn nothing(&self) -> Given {
        Given {
            first: self.first,
            after: self.first - 1 + self.events.len() as u64,
            events: vec![],
        }
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

mod before;
mod doing;
mod looked;
use doing::Doing;
use looked::Looked;
pub use looked::Size;
#[cfg(test)]
mod tests;
