//! A Codex server that says what each test needs, and a page for each session.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};

use super::*;

mod into;

type Queue = Rc<RefCell<VecDeque<Value>>>;
type Page = (String, Sender<String>, Receiver<String>);

/// What Codex was sent, and what it says next.
struct Fake(Queue, Queue);

impl Wire for Fake {
    fn send(&mut self, message: &str) -> io::Result<()> {
        let message = serde_json::from_str(message).map_err(io::Error::other)?;
        self.0.borrow_mut().push_back(message);
        Ok(())
    }

    fn next(&mut self, _: Duration) -> io::Result<Option<String>> {
        Ok(self.1.borrow_mut().pop_front().map(|one| one.to_string()))
    }
}

struct Stage {
    side: Side<Fake>,
    sent: Queue,
    says: Queue,
    opened: Receiver<Page>,
}

impl Stage {
    fn new() -> Self {
        let (sent, says) = (Queue::default(), Queue::default());
        let (tell, opened) = channel();
        let open = move |id: &str, _: &Path| {
            let (session, say, heard) = Session::alone();
            tell.send((id.to_owned(), say, heard)).unwrap();
            session
        };
        let mut side = Side::new(Fake(sent.clone(), says.clone()), Box::new(open));
        side.hear(Message::Answer(Wanted::Ready, Ok(Value::Null)))
            .unwrap();
        Self {
            side,
            sent,
            says,
            opened,
        }
    }

    fn step(&mut self) {
        self.side.step().unwrap();
        while !self.says.borrow().is_empty() {
            self.side.step().unwrap();
        }
    }

    fn says(&mut self, method: &str, params: Value) {
        let message = json!({"method": method, "params": params});
        self.says.borrow_mut().push_back(message);
        self.step();
    }

    fn asks(&mut self, id: u64, method: &str, params: Value) {
        let message = json!({"id": id, "method": method, "params": params});
        self.says.borrow_mut().push_back(message);
        self.step();
    }

    /// The oldest call of this method that has no answer yet.
    fn called(&mut self, method: &str) -> Option<Value> {
        let mut sent = self.sent.borrow_mut();
        let place = sent.iter().position(|one| one["method"] == method)?;
        sent.remove(place)
    }

    fn answers(&mut self, method: &str, key: &str, value: Value) -> Value {
        let call = self.called(method).expect(method);
        let message = json!({"id": call["id"], key: value});
        self.says.borrow_mut().push_back(message);
        self.step();
        call["params"].clone()
    }

    /// One look at what is loaded, where each of these is.
    fn look(&mut self, all: &[&str]) {
        self.side.looked = Some(Instant::now() - LOOK);
        self.step();
        self.answers("thread/loaded/list", "result", json!({"data": all}));
    }

    /// The terminal opens a session, which has no turn yet.
    fn session(&mut self, all: &[&str], about: Value) -> Page {
        self.look(all);
        let about = json!({"thread": about});
        self.answers("thread/read", "result", about);
        let error = json!({"message": "no rollout found"});
        self.answers("thread/resume", "error", error);
        self.opened.try_recv().unwrap()
    }

    /// One that was joined and has nothing to do.
    fn ready() -> (Self, Page) {
        let mut stage = Self::new();
        let page = stage.session(&["one"], json!({"cwd": "/work/shop", "source": "cli"}));
        stage.look(&["one"]);
        let found = json!({"model": "luna", "thread": {"turns": []}});
        stage.answers("thread/resume", "result", found);
        assert_eq!(heard(&page), [json!({"kind": "model", "model": "luna"})]);
        (stage, page)
    }

    fn turn(&mut self, id: &str) {
        self.says(
            "turn/started",
            json!({"threadId": "one", "turn": {"id": id}}),
        );
    }

    fn ends(&mut self, id: &str, status: &str) {
        let turn = json!({"id": id, "status": status, "error": null});
        self.says("turn/completed", json!({"threadId": "one", "turn": turn}));
    }

    fn item(&mut self, state: &str, item: Value) {
        let method = format!("item/{state}");
        self.says(&method, json!({"threadId": "one", "item": item}));
    }

    fn sends(&mut self, page: &Page, order: &Value) {
        page.1.send(order.to_string()).unwrap();
        self.step();
    }

    fn nothing_sent(&self) -> bool {
        let sent = self.sent.borrow();
        sent.iter().all(|one| one["method"] == "initialized")
    }
}

fn heard(page: &Page) -> Vec<Value> {
    let parse = |line: String| serde_json::from_str(&line).unwrap();
    page.2.try_iter().map(parse).collect()
}

fn kinds(page: &Page) -> Vec<String> {
    let kind = |one: &Value| word(one, "kind").to_owned();
    heard(page).iter().map(kind).collect()
}

fn prompt(id: &str, text: &str) -> Value {
    json!({"do": "prompt", "id": id, "text": text})
}

fn typed(text: &str) -> Value {
    json!({"type": "userMessage", "id": "u", "clientId": null, "content": [{"type": "text", "text": text}]})
}

const COMMAND: &str = "item/commandExecution/requestApproval";
const CHANGE: &str = "item/fileChange/requestApproval";

#[test]
fn the_first_prompt_of_a_new_session_can_come_from_the_page() {
    let mut stage = Stage::new();
    let page = stage.session(&["one"], json!({"cwd": "/work/shop", "source": "cli"}));
    stage.sends(&page, &prompt("p", "Go"));
    let turn = json!({"turn": {"id": "t1"}});
    let call = stage.answers("turn/start", "result", turn);
    assert_eq!(call["clientUserMessageId"], "p");
    assert_eq!(call["input"], json!([{"type": "text", "text": "Go"}]));
    // Codex tells of the session only from here on, and what was missed comes along.
    let mut said = typed("Go");
    said["clientId"] = json!("p");
    let words = json!({"type": "agentMessage", "id": "m", "text": "Done."});
    let turn = json!({"id": "t1", "status": "inProgress", "startedAt": 0, "items": [said, words]});
    let found = json!({"model": "luna", "thread": {"turns": [turn]}});
    stage.answers("thread/resume", "result", found);
    stage.ends("t1", "completed");
    let all = heard(&page);
    let kinds: Vec<_> = all.iter().map(|one| word(one, "kind")).collect();
    assert_eq!(kinds, ["said", "model", "start", "start", "text", "end"]);
    assert_eq!(all[0]["from"], "remote");
    assert_eq!(all[3]["begun"], "p");
    assert_eq!(all[4]["add"], "Done.");
}

#[test]
fn what_a_session_did_before_is_not_told_as_news() {
    let mut stage = Stage::new();
    let page = stage.session(&["one"], json!({"cwd": "/work/shop", "source": "cli"}));
    stage.look(&["one"]);
    let ran = json!({"type": "commandExecution", "id": "c", "command": "make",
        "status": "failed", "aggregatedOutput": "no rule"});
    let said = json!({"type": "agentMessage", "id": "m", "text": "Done."});
    let items = [typed("Old"), ran, said];
    let old = json!({"id": "t0", "status": "completed", "startedAt": 5, "items": items});
    let found = json!({"model": "", "thread": {"turns": [old]}});
    stage.answers("thread/resume", "result", found);
    let at = "1970-01-01T00:00:05Z";
    let before = json!({"kind": "before", "all": [
        {"at": at, "from": "terminal", "text": "Old"},
        {"at": at, "tool": "Shell", "detail": "make", "output": "no rule", "ok": false},
        {"at": at, "from": "agent", "text": "Done."},
    ]});
    assert_eq!(heard(&page), [before]);
    stage.sends(&page, &prompt("p", "Go"));
    assert!(stage.called("turn/start").is_some());
}

#[test]
fn a_prompt_waits_for_the_turn_and_only_the_page_s_own_begins_one() {
    let (mut stage, page) = Stage::ready();
    stage.turn("t1");
    stage.item("started", typed("From here"));
    stage.sends(&page, &prompt("p", "Then this"));
    stage.sends(&page, &prompt("q", "And that"));
    assert!(stage.nothing_sent());
    stage.ends("t1", "completed");
    let call = stage.answers("turn/start", "result", json!({"turn": {"id": "t2"}}));
    assert_eq!(call["clientUserMessageId"], "p");
    assert!(stage.nothing_sent());
    let all = heard(&page);
    assert_eq!(all[1]["from"], "terminal");
    assert_eq!(
        (&all[2]["id"], &all[2]["later"]),
        (&json!("p"), &json!(true))
    );
    stage.turn("t2");
    stage.ends("t2", "completed");
    let error = json!({"message": "You have reached your limit"});
    let call = stage.answers("turn/start", "error", error);
    assert_eq!(call["clientUserMessageId"], "q");
    let refused = heard(&page).pop().unwrap();
    assert_eq!(refused["why"], "You have reached your limit");
}

#[test]
fn pictures_go_with_the_prompt_itself() {
    let (mut stage, page) = Stage::ready();
    let order = json!({"do": "prompt", "id": "p", "text": "Look\n\n/given/a.png\n/given/b.pdf",
        "files": ["/given/a.png", "/given/b.pdf"], "pictures": ["/given/a.png"]});
    stage.sends(&page, &order);
    let call = stage.called("turn/start").unwrap();
    assert_eq!(
        call["params"]["input"],
        json!([{"type": "text", "text": order["text"]}, {"type": "localImage", "path": "/given/a.png"}])
    );
}

#[test]
fn what_waits_does_not_begin_once_it_is_turned_off() {
    let (mut stage, page) = Stage::ready();
    stage.turn("t1");
    stage.sends(&page, &prompt("a", "First"));
    stage.sends(&page, &prompt("b", "Second"));
    stage.sends(&page, &json!({"event": "stopped", "reason": "off"}));
    stage.ends("t1", "completed");
    assert!(stage.nothing_sent());
}

#[test]
fn a_change_is_known_from_before_the_session_was_joined() {
    let mut stage = Stage::new();
    let page = stage.session(&["one"], json!({"cwd": "/work/shop", "source": "cli"}));
    stage.look(&["one"]);
    let change = |id: &str| {
        json!({"id": id, "type": "fileChange", "status": "inProgress", "changes": [
            {"path": "/work/shop/a.js", "kind": {"type": "add"}, "diff": "new"}]})
    };
    let turn =
        json!({"id": "t1", "status": "inProgress", "startedAt": now(), "items": [change("f")]});
    let found = json!({"model": "luna", "thread": {"turns": [turn]}});
    stage.answers("thread/resume", "result", found);
    let about = |item: &str| json!({"threadId": "one", "itemId": item});
    // Another thread's turn ends, and takes nothing away from this one.
    let other = json!({"threadId": "sub", "turn": {"id": "t9", "status": "completed"}});
    stage.says("turn/completed", other);
    stage.asks(1, CHANGE, about("f"));
    stage.asks(2, CHANGE, about("unheard"));
    let all = heard(&page);
    let asks: Vec<_> = all.iter().filter(|one| one["kind"] == "ask").collect();
    assert_eq!(
        (&asks[0]["change"], &asks[0]["long"]),
        (&json!("new"), &json!(false))
    );
    assert_eq!(asks[1]["long"], true);
}

#[test]
fn what_no_person_wrote_is_told_apart() {
    let (mut stage, page) = Stage::ready();
    for (id, from) in [
        ("7824e1bf-e7c3-4c5d-8134-8d6f75206b70", "terminal"),
        ("01a2c34f-b037-7293-906f-e5c9cec9e565", "other"),
    ] {
        let mut said = typed("Hello");
        said["clientId"] = json!(id);
        stage.item("started", said);
        assert_eq!(heard(&page).pop().unwrap()["from"], from);
    }
}

#[test]
fn a_command_is_carried_out_only_where_it_means_the_same() {
    let (mut stage, page) = Stage::ready();
    stage.sends(&page, &prompt("a", "/model"));
    stage.sends(&page, &prompt("b", "/nothing at all"));
    let why = |all: Vec<Value>| all.iter().map(|one| one["why"].clone()).collect::<Vec<_>>();
    let refused = [
        Value::Null,
        json!("terminal"),
        Value::Null,
        json!("unknown"),
    ];
    assert_eq!(why(heard(&page)), refused);
    assert!(stage.nothing_sent());
    stage.sends(&page, &prompt("c", "/etc/hosts is wrong"));
    let call = stage.answers("turn/start", "error", json!({"message": "no"}));
    assert_eq!(call["input"][0]["text"], "/etc/hosts is wrong");
    stage.sends(&page, &prompt("d", "/compact"));
    let call = stage.called("thread/compact/start").unwrap();
    assert_eq!(call["params"], json!({"threadId": "one"}));
}

#[test]
fn the_first_answer_counts_and_goes_to_what_was_asked() {
    let (mut stage, page) = Stage::ready();
    stage.turn("t1");
    let params = json!({"threadId": "one", "itemId": "i", "command": "rm a", "cwd": "/work/shop"});
    stage.asks(7, COMMAND, params.clone());
    let ask = heard(&page).pop().unwrap();
    assert_eq!(
        (&ask["id"], &ask["detail"]),
        (&json!("codex-7"), &json!("rm a"))
    );
    stage.sends(
        &page,
        &json!({"do": "answer", "id": "codex-8", "allow": true}),
    );
    assert!(stage.nothing_sent());
    let yes = json!({"do": "answer", "id": "codex-7", "allow": true});
    stage.sends(&page, &yes);
    let reply = stage.sent.borrow_mut().pop_back().unwrap();
    assert_eq!(
        (&reply["id"], &reply["result"]),
        (&json!(7), &json!({"decision": "accept"}))
    );
    let answered = heard(&page).pop().unwrap();
    assert_eq!(
        (&answered["by"], &answered["allow"]),
        (&json!("remote"), &json!(true))
    );
    // The same answer once more, and one after the terminal's, reach nobody.
    stage.sends(&page, &yes);
    stage.asks(9, COMMAND, params);
    stage.says(
        "serverRequest/resolved",
        json!({"threadId": "one", "requestId": 9}),
    );
    assert_eq!(heard(&page).pop().unwrap()["by"], "elsewhere");
    stage.sends(
        &page,
        &json!({"do": "answer", "id": "codex-9", "allow": true}),
    );
    assert!(stage.nothing_sent());
}

#[test]
fn a_question_beside_the_work_is_answered_into_the_running_turn_or_after_it() {
    let (mut stage, page) = Stage::ready();
    let question = |id: &str| {
        let questions = json!([{"title": "Which?", "options": ["Red", "Blue"]}]);
        json!({"type": "agentMessage", "id": id, "text": "", "questions": questions})
    };
    let blue =
        |id: &str| json!({"do": "answer", "id": id, "allow": true, "answers": {"Which?": "Blue"}});
    stage.turn("t1");
    stage.item("completed", question("a"));
    let ask = heard(&page).pop().unwrap();
    assert_eq!(ask["questions"][0]["options"][1]["label"], "Blue");
    stage.sends(&page, &blue("a"));
    let error = json!({"message": "no active turn"});
    let call = stage.answers("turn/steer", "error", error);
    assert_eq!(
        (&call["expectedTurnId"], &call["input"][0]["text"]),
        (&json!("t1"), &json!("Blue"))
    );
    // That turn was over already: the answer begins the next one.
    let call = stage.called("turn/start").unwrap();
    assert_eq!(call["params"]["input"][0]["text"], "Blue");
    heard(&page);
    stage.item("started", typed("Blue"));
    assert_eq!(kinds(&page), [""; 0]);

    stage.item("completed", question("b"));
    stage.ends("t1", "completed");
    assert_eq!(kinds(&page), ["ask", "end", "ask"]);
    stage.turn("t2");
    assert_eq!(kinds(&page), ["answered", "start"]);
    stage.sends(&page, &blue("b"));
    assert!(stage.nothing_sent());
}

#[test]
fn a_plan_is_begun_only_with_a_yes() {
    let (mut stage, page) = Stage::ready();
    for (turn, allow) in [("t1", false), ("t2", true)] {
        stage.turn(turn);
        stage.item(
            "completed",
            json!({"type": "plan", "id": "x", "text": "1. Look"}),
        );
        assert_eq!(kinds(&page).last().unwrap(), "start");
        stage.ends(turn, "completed");
        let ask = heard(&page).pop().unwrap();
        assert_eq!(
            (&ask["plan"], &ask["detail"]),
            (&json!(true), &json!("1. Look"))
        );
        let answer = json!({"do": "answer", "id": ask["id"], "allow": allow});
        stage.sends(&page, &answer);
        assert_eq!(stage.nothing_sent(), !allow);
    }
    let call = stage.called("turn/start").unwrap();
    let mode = json!({"mode": "default", "settings": {"model": "luna"}});
    assert_eq!(call["params"]["collaborationMode"], mode);
    assert_eq!(call["params"]["input"][0]["text"], "Implement the plan.");
    // A turn that was stopped leaves nothing to begin.
    stage.turn("t3");
    stage.item(
        "completed",
        json!({"type": "plan", "id": "y", "text": "2. Go"}),
    );
    stage.ends("t3", "interrupted");
    let last = heard(&page).pop().unwrap();
    assert_eq!(
        (&last["kind"], &last["stopped"]),
        (&json!("end"), &json!(true))
    );
}

#[test]
fn the_page_shows_the_session_that_the_terminal_shows() {
    let (mut stage, first) = Stage::ready();
    stage.turn("t1");
    let second = stage.session(&["one", "two"], json!({"cwd": "/work", "source": "cli"}));
    assert_eq!(second.0, "two");
    // The one that was left goes on until its work is done.
    stage.item("started", typed("Still here"));
    assert_eq!(kinds(&first), ["start", "said"]);
    stage.ends("t1", "completed");
    assert_eq!(kinds(&first), ["end"]);
    assert!(stage.called("thread/unsubscribe").is_some());
    // From there on it takes nothing.
    assert!(first.1.send(prompt("p", "Go").to_string()).is_err());
    stage.look(&["one"]);
    assert!(stage.side.known.len() == 1);
}

#[test]
fn a_subagent_asks_its_person_and_codex_s_own_threads_stay_out() {
    let (mut stage, page) = Stage::ready();
    stage.look(&["one", "sub", "title"]);
    let sub = json!({"thread": {"cwd": "/work/shop", "parentThreadId": "one", "source": {"subAgent": {}}}});
    stage.answers("thread/read", "result", sub);
    stage.answers(
        "thread/read",
        "result",
        json!({"thread": {"ephemeral": true}}),
    );
    assert!(stage.opened.try_recv().is_err());
    let ask =
        |thread: &str| json!({"threadId": thread, "itemId": "i", "command": "ls", "cwd": "/etc"});
    stage.asks(1, COMMAND, ask("title"));
    stage.asks(2, COMMAND, ask("sub"));
    let all = heard(&page);
    assert_eq!(all.len(), 1);
    assert_eq!(
        (&all[0]["id"], &all[0]["more"]),
        (&json!("codex-2"), &json!("cwd: /etc"))
    );
}

#[test]
fn a_stop_names_the_running_turn() {
    let (mut stage, page) = Stage::ready();
    stage.sends(&page, &json!({"do": "stop"}));
    assert!(stage.nothing_sent());
    stage.turn("t1");
    stage.sends(&page, &json!({"do": "stop"}));
    let call = stage.called("turn/interrupt").unwrap();
    assert_eq!(call["params"], json!({"threadId": "one", "turnId": "t1"}));
}
