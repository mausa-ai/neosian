//! What an open session did, for as long as it is open: numbered, shortened and
//! only in memory. A page asks for what came after the last it has.

use std::collections::{HashSet, VecDeque};

use serde_json::{Map, Value, json};

use crate::chat::crypto::random;
use crate::store::time::Stamp;

/// How much of a detail or an output the page shows.
const SHOWN: usize = 6_000;
/// A prompt as long as the page takes one.
pub const PROMPT: usize = 20_000;
const EVENTS: usize = 5_000;
const BYTES: usize = 4 * 1024 * 1024;
/// One event, and all of one answer, as they are inside a frame. The host takes
/// frames of 256 KiB.
const ONE: usize = 100_000;
const ANSWER: usize = 180_000;
const MANY: usize = 1_000;
const KINDS: [&str; 11] = [
    "model", "said", "refused", "start", "text", "tool", "done", "ask", "answered", "end", "closed",
];

pub struct Kept {
    /// New with each start, so a page never mixes two of them.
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
    asked_at: String,
    asks: Vec<Open>,
    prompts: HashSet<String>,
}

/// A question that is open.
struct Open {
    id: String,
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

/// Its length as a string inside a frame.
fn weight(event: &str) -> usize {
    json!(event).to_string().len()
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
    Value::Object(event.clone()).to_string()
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
            asked_at: now(),
            asks: vec![],
            prompts: HashSet::new(),
        }
    }

    /// One line of the session's plugin.
    pub fn take(&mut self, line: &str) {
        let Ok(Value::Object(mut event)) = serde_json::from_str(line) else {
            return;
        };
        let word = |key: &str| event.get(key).and_then(Value::as_str);
        let Some(kind) = word("kind").filter(|kind| KINDS.contains(kind)) else {
            return;
        };
        match kind {
            "model" => self.model = word("model").map(|name| name.chars().take(100).collect()),
            "said" if word("from") != Some("other") => self.asked_at = now(),
            "start" => self.working = true,
            "end" | "closed" => {
                self.working = false;
                self.asks.clear();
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

    /// Whether this prompt is a new one: sent twice, it runs once.
    pub fn prompt(&mut self, id: &str) -> bool {
        self.prompts.insert(id.into())
    }

    /// Take the page's answer to a question that is open and that it has not
    /// answered. What it could not show whole it may refuse and not allow.
    /// Says whether the agent wanted to know something.
    pub fn answer(&mut self, id: &str, allow: bool) -> Option<bool> {
        let open = self.asks.iter_mut().find(|open| open.id == id)?;
        if open.answered || (allow && open.long) {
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
        let mut about = json!({"folder": self.folder, "model": self.model});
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

#[cfg(test)]
mod tests {
    use super::{ANSWER, Given, Kept, ONE, weight};
    use serde_json::{Value, json};

    fn state(kept: &Kept) -> String {
        kept.shown()["state"].as_str().unwrap().to_owned()
    }

    fn take(kept: &mut Kept, event: &Value) {
        kept.take(&event.to_string());
    }

    fn all(kept: &Kept) -> Vec<Value> {
        let given = kept.after(None, 0).unwrap();
        let read = |event: &String| serde_json::from_str(event).unwrap();
        given.events.iter().map(read).collect()
    }

    #[test]
    fn a_page_goes_on_where_it_was() {
        let mut kept = Kept::new("shop");
        let run = kept.run.clone();
        assert_eq!(kept.after(None, 0).unwrap().events.len(), 0);
        assert_eq!(kept.after(Some(&run), 0), None);
        for text in ["a", "b", "c"] {
            take(
                &mut kept,
                &json!({"kind": "text", "step": "1", "add": text}),
            );
        }
        let given = kept.after(Some(&run), 2).unwrap();
        assert_eq!((given.first, given.after, given.events.len()), (1, 2, 1));
        assert_eq!(kept.after(Some(&run), 3), None);
        // Another start knows nothing of the numbers of this one.
        assert_eq!(kept.after(Some("other"), 3).unwrap().events.len(), 3);
        // A number from nowhere gets nothing, and no panic.
        assert_eq!(kept.after(Some(&run), u64::MAX), None);
        assert_eq!(kept.nothing().after, 3);
    }

    #[test]
    fn the_oldest_events_go_first_and_the_page_learns_it() {
        let mut kept = Kept::new("shop");
        for _ in 0..5_010 {
            take(&mut kept, &json!({"kind": "start", "begun": null}));
        }
        let Given {
            first,
            after,
            events,
        } = kept.after(None, 0).unwrap();
        assert_eq!((first, after, events.len()), (11, 10, 1_000));
        let run = kept.run.clone();
        assert_eq!(kept.after(Some(&run), 3).unwrap().after, 10);
        assert_eq!(kept.after(Some(&run), 5_009).unwrap().events.len(), 1);
    }

    #[test]
    fn an_answer_fits_into_a_frame_and_the_rest_follows() {
        let mut kept = Kept::new("shop");
        for _ in 0..100 {
            let output = "\u{1}\"\\".repeat(2_000);
            take(
                &mut kept,
                &json!({"kind": "done", "id": "1", "ok": true, "output": output}),
            );
        }
        let run = kept.run.clone();
        let (mut after, mut turns) = (0, 0);
        while let Some(given) = kept.after(Some(&run), after) {
            let frame: usize = given.events.iter().map(|event| weight(event)).sum();
            assert!(!given.events.is_empty() && frame <= ANSWER);
            after += given.events.len() as u64;
            turns += 1;
        }
        assert_eq!(after, 100);
        assert!(turns > 1);
    }

    #[test]
    fn a_question_is_whole_or_says_that_it_is_not() {
        let mut kept = Kept::new("shop");
        let ask = |id: &str, detail: String| json!({"kind": "ask", "id": id, "detail": detail});
        take(&mut kept, &ask("1", "x".repeat(50_000)));
        take(&mut kept, &ask("2", "\u{0}".repeat(50_000)));
        take(
            &mut kept,
            &json!({"kind": "tool", "id": "3", "detail": "x".repeat(50_000)}),
        );
        let events = all(&kept);
        assert_eq!(events[0]["long"], false);
        assert_eq!(events[0]["detail"].as_str().unwrap().len(), 50_000);
        assert_eq!(events[1]["long"], true);
        assert_eq!(events[2]["detail"].as_str().unwrap().chars().count(), 6_002);
        let given = kept.after(None, 0).unwrap();
        assert!(given.events.iter().all(|event| weight(event) <= ONE));
    }

    #[test]
    fn the_state_is_what_the_session_does() {
        let mut kept = Kept::new("shop");
        assert_eq!(state(&kept), "ready");
        take(&mut kept, &json!({"kind": "start"}));
        assert_eq!(state(&kept), "working");
        for id in ["1", "2"] {
            take(&mut kept, &json!({"kind": "ask", "id": id, "detail": "ls"}));
        }
        assert_eq!(state(&kept), "waiting");
        take(&mut kept, &json!({"kind": "answered", "id": "1"}));
        assert_eq!(state(&kept), "waiting");
        take(&mut kept, &json!({"kind": "end"}));
        assert_eq!(state(&kept), "ready");
        take(&mut kept, &json!({"kind": "model", "model": "opus"}));
        let about = kept.shown()["about"].as_str().unwrap().to_owned();
        assert_eq!(about, r#"{"folder":"shop","model":"opus"}"#);
        kept.session = Some("w-1".into());
        let about = kept.shown()["about"].as_str().unwrap().to_owned();
        assert_eq!(about, r#"{"folder":"shop","model":"opus","session":"w-1"}"#);
    }

    #[test]
    fn a_prompt_runs_once_and_a_question_is_answered_once() {
        let mut kept = Kept::new("shop");
        assert!(kept.prompt("a") && !kept.prompt("a") && kept.prompt("b"));
        assert_eq!(kept.answer("1", true), None);
        take(
            &mut kept,
            &json!({"kind": "ask", "id": "1", "detail": "ls"}),
        );
        assert_eq!(kept.answer("1", true), Some(false));
        assert_eq!(kept.answer("1", true), None);
        take(
            &mut kept,
            &json!({"kind": "ask", "id": "2", "detail": "ls"}),
        );
        take(&mut kept, &json!({"kind": "end"}));
        assert_eq!(kept.answer("2", true), None);
    }

    #[test]
    fn what_the_page_could_not_show_whole_it_may_only_refuse() {
        let mut kept = Kept::new("shop");
        let ask = |id: &str, detail: &str, questions: Value| {
            json!({"kind": "ask", "id": id,
            "tool": "Bash", "detail": detail, "questions": questions})
        };
        take(&mut kept, &ask("1", &"x".repeat(ONE), Value::Null));
        assert_eq!(all(&kept)[0]["long"], true);
        assert_eq!(kept.answer("1", true), None);
        assert_eq!(kept.answer("1", false), Some(false));
        take(&mut kept, &ask("2", "", json!([{"question": "Colour?"}])));
        assert_eq!(kept.answer("2", true), Some(true));
        // One that shows nothing, or of which the agent knows only a part.
        take(&mut kept, &ask("3", " ", Value::Null));
        let mut part = ask("4", "a.js", Value::Null);
        part["long"] = json!(true);
        take(&mut kept, &part);
        for id in ["3", "4"] {
            assert_eq!(kept.answer(id, true), None);
            assert_eq!(kept.answer(id, false), Some(false));
        }
    }

    #[test]
    fn a_question_that_is_asked_again_is_a_new_one() {
        let mut kept = Kept::new("shop");
        take(
            &mut kept,
            &json!({"kind": "ask", "id": "1", "detail": "ls"}),
        );
        assert_eq!(kept.answer("1", true), Some(false));
        take(
            &mut kept,
            &json!({"kind": "ask", "id": "1-1", "instead": "1", "detail": "rm x"}),
        );
        // An answer to the one before does not count for it.
        assert_eq!(kept.answer("1", true), None);
        assert_eq!(kept.answer("1-1", true), Some(false));
        take(&mut kept, &json!({"kind": "answered", "id": "1-1"}));
        assert_eq!(state(&kept), "ready");
    }

    #[test]
    fn what_is_no_event_is_not_kept() {
        let mut kept = Kept::new("shop");
        for line in [
            "",
            "x",
            "[]",
            "{}",
            r#"{"kind":"runs"}"#,
            r#"{"kind":"ask"}"#,
        ] {
            kept.take(line);
        }
        assert_eq!(all(&kept).len(), 0);
    }
}
