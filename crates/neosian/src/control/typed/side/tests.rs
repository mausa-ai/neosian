//! A window that behaves as the real programs did on 2027-01-01, one step at a time.

use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};

use serde_json::json;

use super::*;

mod answers;

const COMMAND: &str = "sleep 20 && echo one";
const TIMES: Times = Times {
    look: Duration::from_millis(1),
    quiet: Duration::from_millis(40),
    draws: Duration::from_millis(60),
    begins: Duration::from_millis(150),
    still: Duration::from_millis(40),
    again: Duration::from_millis(30),
    stands: Duration::from_millis(40),
    apart: Duration::from_millis(20),
};

/// What the made-up program shows.
#[derive(Clone, PartialEq)]
enum Shows {
    Rest,
    Work,
    Asks(&'static str),
    Other,
}

struct Made {
    shows: Shows,
    field: String,
    /// Everything that neosian typed.
    typed: Vec<String>,
    held: usize,
    /// When the person pressed a key.
    pressed: Option<Instant>,
    /// It does not take what is typed.
    deaf: bool,
}

#[derive(Clone)]
struct Window(Kind, Arc<Mutex<Made>>);

impl Window {
    fn change(&self, change: impl FnOnce(&mut Made)) {
        change(&mut self.1.lock().unwrap());
    }

    fn typed(&self) -> Vec<String> {
        std::mem::take(&mut self.1.lock().unwrap().typed)
    }
}

impl Glass for Window {
    fn picture(&self) -> Picture {
        let made = self.1.lock().unwrap();
        let rule = "─".repeat(60);
        let field = format!("> {}", made.field.replace('\n', "\n  "));
        let text = match (self.0, &made.shows) {
            (_, Shows::Other) => "Pick a session".to_owned(),
            (Kind::Vibe, Shows::Rest) => format!("\n{rule}\n{field}\n{rule}\n/demo"),
            (Kind::Vibe, Shows::Work) => {
                format!("⠉⠁ Running… (7s Esc to interrupt)\n{rule}\n{field}\n{rule}\n/demo")
            }
            (Kind::Vibe, Shows::Asks(command)) => format!(
                "┌────────────┐\n│ Allow Vibe to run this command? │\n│ {command} │\n│ │\n\
                │ 1. Allow once │\n│ 2. Always allow │\n│ 3. Deny │\n│ │\n\
                │ ↑↓/jk navigate  Enter select  Esc reject │\n└────────────┘\n/demo"
            ),
            (Kind::Agy, Shows::Rest) => format!("{rule}\n{field}\n{rule}\n? for shortcuts"),
            (Kind::Agy, _) => format!("{rule}\n{field}\n{rule}\nesc to cancel"),
        };
        Picture {
            rows: text.split('\n').map(str::to_owned).collect(),
            pastes: true,
        }
    }

    fn quiet(&self) -> Option<Duration> {
        self.1.lock().unwrap().pressed.map(|at| at.elapsed())
    }

    fn hold(&self) {
        self.1.lock().unwrap().held += 1;
    }

    fn let_go(&self) {
        self.1.lock().unwrap().held -= 1;
    }

    fn write(&self, bytes: &[u8]) -> io::Result<()> {
        let mut made = self.1.lock().unwrap();
        assert_eq!(made.held, 1, "the keys are not neosian's");
        let typed = String::from_utf8(bytes.to_vec()).unwrap();
        let text = typed.strip_prefix("\x1b[200~").map(str::to_owned);
        made.typed.push(typed);
        if made.deaf {
            return Ok(());
        }
        if let Some(text) = text {
            made.field += text.strip_suffix("\x1b[201~").unwrap();
        } else if bytes == b"\r" {
            made.field.clear();
            made.shows = Shows::Work;
        } else if let Shows::Asks(_) = made.shows {
            made.shows = Shows::Work;
        } else if bytes == b"\x15" {
            let all = made.field.trim_end_matches('\n').len();
            let line = made.field.rfind('\n').map_or(0, |at| at + 1);
            made.field.truncate(line.min(all));
        }
        Ok(())
    }
}

struct Trial {
    side: Side<Window>,
    window: Window,
    hooks: Sender<Value>,
    say: Sender<String>,
    heard: Receiver<String>,
    opened: Receiver<String>,
}

impl Trial {
    fn of(kind: Kind) -> Self {
        let window = Window(
            kind,
            Arc::new(Mutex::new(Made {
                shows: Shows::Rest,
                field: String::new(),
                typed: vec![],
                held: 0,
                pressed: None,
                deaf: false,
            })),
        );
        let (hooks, told) = channel();
        let (open, opened) = channel();
        let (session, say, heard) = Session::alone();
        // A second session of the same window is not heard here, only that it was opened.
        let first = Mutex::new(Some(session));
        let opens = Box::new(move |name: &str| {
            open.send(name.to_owned()).unwrap();
            let first = first.lock().unwrap().take();
            first.unwrap_or_else(|| Session::alone().0)
        });
        let folders = (Path::new("/home/ada"), Path::new("/home/ada/demo"));
        let mut side = Side::new(kind, window.clone(), told, folders, opens);
        side.times = TIMES;
        opened.recv().unwrap();
        Self {
            side,
            window,
            hooks,
            say,
            heard,
            opened,
        }
    }

    fn hook(&mut self, rest: Value) {
        let mut all = json!({"session_id": "01a2", "conversationId": "98cb",
            "rootConversationId": "98cb", "lastUserInput": "Go", "invocationNum": 0});
        let Value::Object(rest) = rest else { panic!() };
        all.as_object_mut().unwrap().extend(rest);
        self.hooks.send(all).unwrap();
        self.side.step();
    }

    fn begins(&mut self, prompt: &str) {
        self.hook(json!({"hook_event_name": "pre_agent", "input_kind": "user",
            "prompt": prompt}));
    }

    fn call(&mut self, id: &str, command: &str, more: u32) {
        self.hook(
            json!({"hook_event_name": "pre_tool", "tool_name": "file_system.bash",
            "tool_call_id": id, "tool_input": {"command": command, "timeout": more}}),
        );
    }

    fn order(&mut self, order: Value) {
        self.say.send(order.to_string()).unwrap();
        self.side.step();
    }

    fn prompt(&mut self, id: &str, text: &str) {
        self.order(json!({"do": "prompt", "id": id, "text": text}));
    }

    fn answer(&mut self, id: &str, allow: bool) {
        self.order(json!({"do": "answer", "id": id, "allow": allow}));
    }

    fn all(&self) -> Vec<Value> {
        let all = self.heard.try_iter();
        all.map(|one| serde_json::from_str(&one).unwrap()).collect()
    }

    /// Goes on until the page hears something of this kind.
    fn until(&mut self, kind: &str) -> Value {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            self.side.step();
            while let Ok(one) = self.heard.try_recv() {
                let one: Value = serde_json::from_str(&one).unwrap();
                if one["kind"] == kind {
                    return one;
                }
            }
            std::thread::sleep(TIMES.look);
        }
        panic!("no {kind} came");
    }

    fn goes_on(&mut self, time: Duration) {
        let end = Instant::now() + time;
        while Instant::now() < end {
            self.side.step();
            std::thread::sleep(TIMES.look);
        }
    }

    /// A turn that asks about `COMMAND`.
    fn asked(&mut self) -> Value {
        self.window.change(|made| made.shows = Shows::Work);
        self.begins("Go");
        self.call("call 1", COMMAND, 1);
        self.window.change(|made| made.shows = Shows::Asks(COMMAND));
        self.until("ask")
    }
}

#[test]
fn a_prompt_is_typed_and_counts_once_the_program_says_so() {
    let mut trial = Trial::of(Kind::Vibe);
    trial.prompt("p1", "  Say one\r\nand\ttwo\x1b[201~\x03 @ada ");
    let paste = "\x1b[200~Say one\nand    two[201~ @ada \x1b[201~";
    assert_eq!(trial.window.typed(), [paste, "\r"]);
    let told = trial.all();
    assert!(
        told.iter()
            .any(|one| one["kind"] == "said" && one["later"] == false)
    );
    assert!(!told.iter().any(|one| one["kind"] == "start"));
    trial.begins("Say one and    two[201~ @ada");
    let begun: Vec<_> = trial.all().iter().map(|one| one["begun"].clone()).collect();
    assert!(begun.contains(&json!("p1")));
    // The same again in the window is the person's there.
    trial.hook(json!({"hook_event_name": "post_agent"}));
    trial.begins("Say one and    two[201~ @ada");
    assert_eq!(trial.until("said")["from"], "terminal");
}

#[test]
fn nothing_is_typed_while_somebody_writes_there() {
    let mut trial = Trial::of(Kind::Vibe);
    trial.goes_on(TIMES.look * 3);
    assert_eq!(trial.until("field")["free"], true);
    trial.window.change(|made| {
        made.field = "half a".into();
        made.pressed = Some(Instant::now());
    });
    trial.prompt("p1", "Say one");
    assert_eq!(trial.until("field")["free"], false);
    let no = trial.until("refused");
    assert_eq!((&no["id"], &no["why"]), (&json!("p1"), &json!("field")));
    assert!(trial.window.typed().is_empty());

    // The field is empty again, but the last key was only just now.
    trial.window.change(|made| {
        made.field.clear();
        made.pressed = Some(Instant::now());
    });
    let before = Instant::now();
    trial.prompt("p2", "Say two");
    while trial.window.typed().is_empty() {
        assert!(before.elapsed() < Duration::from_secs(5));
        trial.side.step();
    }
    assert!(before.elapsed() >= TIMES.quiet);
}

#[test]
fn what_does_not_stand_in_the_field_is_not_sent() {
    let mut trial = Trial::of(Kind::Vibe);
    trial.window.change(|made| made.deaf = true);
    trial.prompt("p1", "Say one");
    assert_eq!(trial.until("refused")["why"], "field");
    assert_eq!(trial.window.typed(), ["\x1b[200~Say one\x1b[201~"]);
    // Another view of the program takes nothing at all.
    trial.window.change(|made| made.shows = Shows::Other);
    trial.prompt("p2", "Say two");
    assert_eq!(trial.until("refused")["why"], "field");
    assert!(trial.window.typed().is_empty());
}

#[test]
fn a_prompt_that_shows_too_late_is_taken_away_again() {
    let mut trial = Trial::of(Kind::Vibe);
    trial.window.change(|made| made.deaf = true);
    trial.prompt("p1", "Say one\nand two");
    assert_eq!(trial.until("refused")["why"], "field");
    trial.window.change(|made| {
        made.deaf = false;
        made.field = "Say one\nand two".into();
    });
    assert_eq!(trial.until("field")["free"], true);
    assert_eq!(trial.window.1.lock().unwrap().field, "");
    // What the person writes there later is theirs.
    trial
        .window
        .change(|made| made.field = "Say one\nand two".into());
    trial.goes_on(TIMES.draws);
    assert_eq!(trial.window.1.lock().unwrap().field, "Say one\nand two");
}

#[test]
fn a_prompt_that_the_program_never_names_is_not_sure() {
    let mut trial = Trial::of(Kind::Vibe);
    trial.prompt("p1", "Say one");
    let no = trial.until("refused");
    assert_eq!((&no["id"], &no["why"]), (&json!("p1"), &json!("unsure")));
}

#[test]
fn commands_are_for_the_terminal() {
    let mut trial = Trial::of(Kind::Vibe);
    for (text, why) in [
        ("/clear", "terminal"),
        (" !rm -r x", "shell"),
        // What is taken out before it is typed hides nothing.
        ("\u{1}!rm -r x", "shell"),
        ("\u{200b}\u{feff} !rm -r x", "shell"),
        ("\x1b/exit", "terminal"),
    ] {
        trial.prompt("p1", text);
        assert_eq!(trial.until("refused")["why"], why);
    }
    assert!(trial.window.typed().is_empty());
    trial.prompt("p2", "/Users/ada/a.txt is a file");
    let paste = "\x1b[200~ /Users/ada/a.txt is a file\x1b[201~";
    assert_eq!(trial.window.typed(), [paste, "\r"]);
}

#[test]
fn a_prompt_waits_until_the_field_is_free() {
    let mut trial = Trial::of(Kind::Vibe);
    trial.window.change(|made| made.shows = Shows::Work);
    trial.begins("Go");
    assert_eq!(trial.until("field")["free"], false);
    trial.window.change(|made| made.shows = Shows::Rest);
    trial.hook(json!({"hook_event_name": "post_agent"}));
    assert_eq!(trial.until("field")["free"], true);
}

#[test]
fn another_session_in_the_window_is_another_one_on_the_page() {
    let mut trial = Trial::of(Kind::Vibe);
    trial.hook(json!({"hook_event_name": "session_start"}));
    assert_eq!(trial.until("native")["id"], "01a2");
    assert!(trial.opened.try_recv().is_err());
    trial.hook(json!({"hook_event_name": "session_start", "session_id": "01a3"}));
    assert_eq!(trial.opened.try_recv().unwrap(), "01a3");
}

#[test]
fn antigravity_comes_back_to_what_it_left_running() {
    let mut trial = Trial::of(Kind::Agy);
    trial.window.change(|made| made.shows = Shows::Work);
    trial.hook(json!({"hookEventName": "PreInvocation"}));
    assert_eq!(trial.until("said")["text"], "Go");
    trial.window.change(|made| made.shows = Shows::Rest);
    trial.hook(json!({"hookEventName": "Stop", "fullyIdle": false}));
    assert_eq!(trial.until("end")["stopped"], false);
    assert_eq!(trial.until("field")["free"], true);
    // Nobody wrote it again.
    trial.window.change(|made| made.shows = Shows::Work);
    trial.hook(json!({"hookEventName": "PreInvocation"}));
    trial.hook(json!({"hookEventName": "Stop", "fullyIdle": true}));
    let told = trial.all();
    let kinds: Vec<_> = told.iter().filter_map(|one| one["kind"].as_str()).collect();
    assert!(
        kinds.contains(&"start") && kinds.contains(&"end"),
        "{kinds:?}"
    );
    assert!(!kinds.contains(&"said"));
    // Now somebody did.
    trial.hook(json!({"hookEventName": "PreInvocation"}));
    assert_eq!(trial.until("said")["text"], "Go");
}
