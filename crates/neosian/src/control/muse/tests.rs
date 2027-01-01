//! A Muse that says what each test needs, and the page of its session.

mod steps;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender};

use serde_json::{Value, json};

use super::*;

type Queue = Rc<RefCell<VecDeque<Value>>>;

/// What Muse was sent, and what it says next.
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
    talk: Talk<Fake>,
    sent: Queue,
    says: Queue,
    page: Option<(Sender<String>, Receiver<String>)>,
}

impl Stage {
    /// A session that was joined: what it did, and what it asks now.
    fn joined(about: Value, items: Value, open: Value) -> Self {
        let (sent, says) = (Queue::default(), Queue::default());
        let talk = Talk::new(Fake(sent.clone(), says.clone()), "one").unwrap();
        let page = None;
        let mut stage = Self {
            talk,
            sent,
            says,
            page,
        };
        stage.answers("initialize", "result", json!({}));
        let mut session = json!({"workspaceRoot": "/work/shop", "modelId": "spark"});
        for (key, value) in about.as_object().unwrap() {
            session[key] = value.clone();
        }
        let found = json!({"session": session, "history": {"items": items}});
        let asked = stage.answers("session/resume", "result", found);
        assert_eq!(asked["sessionId"], "one");
        let skills = json!([{"selector": "shop:tidy", "aliases": ["tidy"]}]);
        stage.answers("skill/list", "result", json!({"skills": skills}));
        stage.answers("approval/listPending", "result", open);
        stage
    }

    fn ready() -> Self {
        let stage = Self::joined(json!({}), json!([]), json!({}));
        assert_eq!(stage.heard(), [json!({"kind": "model", "model": "spark"})]);
        stage
    }

    fn step(&mut self) {
        loop {
            let mut opened = None;
            let mut open = |id: &str, folder: &Path| {
                assert_eq!((id, folder), ("one", Path::new("/work/shop")));
                let (session, say, heard) = Session::alone();
                opened = Some((say, heard));
                session
            };
            self.talk.step(Duration::ZERO, &mut open).unwrap();
            self.page = opened.or(self.page.take());
            if self.says.borrow().is_empty() {
                return;
            }
        }
    }

    fn says(&mut self, method: &str, params: Value) {
        let message = json!({"method": method, "params": params});
        self.says.borrow_mut().push_back(message);
        self.step();
    }

    fn item(&mut self, state: &str, item: Value) {
        self.says(&format!("item/{state}"), json!({"item": item}));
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

    fn sends(&mut self, order: Value) {
        let (say, _) = self.page.as_ref().unwrap();
        say.send(order.to_string()).unwrap();
        self.step();
    }

    fn heard(&self) -> Vec<Value> {
        let parse = |line: String| serde_json::from_str(&line).unwrap();
        let (_, heard) = self.page.as_ref().unwrap();
        heard.try_iter().map(parse).collect()
    }

    fn turn(&mut self, id: &str) {
        self.says("turn/started", json!({"turnId": id}));
    }
}

fn prompt(id: &str, text: &str) -> Value {
    json!({"do": "prompt", "id": id, "text": text})
}

fn answer(id: &str, allow: bool) -> Value {
    json!({"do": "answer", "id": id, "allow": allow})
}

fn shell(id: &str, step: u64) -> Value {
    let one = |id: &str, decision: &str, scope: &str| json!({"choiceId": id, "decision": decision, "scope": scope});
    json!({"approvalId": id, "toolName": "bash", "rawArgs": "{}", "currentRequirementId": step,
        "subject": {"kind": "shell", "command": "touch a && ls", "workspaceRoot": "/work/shop"},
        "availableChoices": [one("rule", "approvedPolicyAmendment", "localPersistent"),
            one("yes", "approved", "once"), one("no", "abort", "once")]})
}

#[test]
fn a_prompt_of_the_page_is_told_apart_from_a_typed_one() {
    let mut stage = Stage::ready();
    stage.sends(prompt("p", "Go"));
    let sent = stage.answers("turn/start", "result", json!({"status": "accepted"}));
    assert_eq!(sent["input"], json!([{"type": "text", "text": "Go"}]));
    assert_eq!(sent["ifBusy"], "queue");
    stage.turn("t1");
    let said = |command: &Value, text: &str| json!({"itemId": "u", "kind": "userMessage", "text": text, "commandId": command});
    stage.item("completed", said(&sent["commandId"], "Go"));
    stage.item("completed", said(&json!("other"), "Typed"));
    stage.item(
        "completed",
        json!({"itemId": "s", "kind": "scheduledFire", "text": "Check"}),
    );
    let words = json!({"itemId": "m", "kind": "agentMessage", "text": ""});
    stage.item("started", words.clone());
    stage.says(
        "item/delta",
        json!({"itemId": "m", "field": "text", "delta": "Do"}),
    );
    stage.says("item/delta", json!({"itemId": "m", "delta": "ne."}));
    let mut whole = words;
    whole["text"] = json!("Done.");
    stage.item("completed", whole);
    // What it thinks and what its reminders do is not told.
    stage.item("started", json!({"itemId": "r", "kind": "reasoning"}));
    stage.says(
        "item/delta",
        json!({"itemId": "r", "field": "summary.0", "delta": "Hm"}),
    );
    stage.says(
        "turn/completed",
        json!({"turnId": "t1", "terminal": "completed"}),
    );
    let all = stage.heard();
    let from: Vec<_> = all.iter().filter_map(|one| one["from"].as_str()).collect();
    assert_eq!(from, ["remote", "terminal", "other"]);
    let text: String = all.iter().filter_map(|one| one["add"].as_str()).collect();
    assert_eq!(text, "Done.");
    let last = all.last().unwrap();
    assert_eq!(
        (&last["kind"], &last["stopped"]),
        (&json!("end"), &json!(false))
    );
}

#[test]
fn a_command_is_shown_with_what_it_gave_back() {
    let mut stage = Stage::ready();
    stage.turn("t1");
    let args = r#"{"command":"ls"}"#;
    let call = json!({"itemId": "c", "kind": "toolCall", "tool": "bash", "args": args, "status": "inProgress"});
    stage.item("started", call.clone());
    let mut ended = call;
    ended["status"] = json!("completed");
    ended["visibleOutput"] = json!(r#"{"exit_code":0,"output":"a b"}"#);
    stage.item("completed", ended);
    let own = json!({"itemId": "s", "kind": "userShell", "commandText": "pwd", "status": "failed", "visibleOutput": "no"});
    stage.item("completed", own);
    let all = stage.heard();
    let shown = json!({"kind": "tool", "id": "c", "tool": "bash", "detail": "ls"});
    assert_eq!(all[1], shown);
    assert_eq!(
        all[2],
        json!({"kind": "done", "id": "c", "ok": true, "output": "a b"})
    );
    assert_eq!(
        (&all[3]["detail"], &all[4]["ok"]),
        (&json!("pwd"), &json!(false))
    );
}

#[test]
fn a_prompt_goes_into_the_turn_that_runs_when_the_person_wants_it() {
    let mut stage = Stage::ready();
    stage.turn("t1");
    let mut now = prompt("p", "Skip the docs");
    now["now"] = json!(true);
    stage.sends(now);
    let sent = stage.answers("turn/start", "result", json!({"status": "accepted"}));
    assert_eq!(sent["ifBusy"], "steer");
    stage.heard();
    stage.item(
        "completed",
        json!({"itemId": "u", "kind": "userMessage", "text": "Skip the docs", "commandId": sent["commandId"]}),
    );
    assert_eq!(stage.heard(), [json!({"kind": "start", "begun": "p"})]);
}

#[test]
fn a_question_takes_the_words_of_the_page() {
    let mut stage = Stage::ready();
    stage.turn("t1");
    let one = json!({"id": "q", "question": "Which?", "selection": {"mode": "single"},
        "options": [{"label": "Red"}, {"label": "Blue"}]});
    let asked = |id: &str| json!({"userInputId": id, "questions": [one]});
    // The call that asks is not shown beside its question.
    stage.item(
        "started",
        json!({"itemId": "c", "kind": "toolCall", "tool": "request_user_input"}),
    );
    stage.says("userInput/requested", asked("a"));
    let mut yes = answer("muse-a", true);
    yes["answers"] = json!({"Which?": "Red"});
    stage.sends(yes);
    let sent = stage.answers("userInput/answer", "result", json!({}));
    assert_eq!(
        sent["answers"],
        json!([{"questionId": "q", "selectedLabel": "Red"}])
    );
    let settled = json!({"userInputId": "a", "decidedByCommandId": sent["commandId"]});
    stage.says("userInput/settled", settled);
    let all = stage.heard();
    assert_eq!(kinds(&all), ["start", "ask", "answered"]);
    assert_eq!(all[2]["answers"], json!(["Red"]));

    // Muse says why an answer cannot be taken, and the question stands.
    stage.says("userInput/requested", asked("b"));
    stage.sends(answer("muse-b", false));
    let error = json!({"message": "too late"});
    stage.answers("userInput/cancel", "error", error);
    let last = stage.heard().pop().unwrap();
    assert_eq!(
        (&last["id"], &last["why"]),
        (&json!("muse-b#1"), &json!("too late"))
    );
}

fn kinds(all: &[Value]) -> Vec<&str> {
    all.iter().filter_map(|one| one["kind"].as_str()).collect()
}

#[test]
fn a_command_goes_where_muse_takes_it() {
    let mut stage = Stage::ready();
    stage.sends(prompt("a", "/tidy the shelf"));
    let sent = stage.answers("turn/start", "error", json!({"message": "no such skill"}));
    let part = json!([{"type": "skill", "selector": "shop:tidy", "arguments": "the shelf"}]);
    assert_eq!(sent["input"], part);
    stage.sends(prompt("b", "/model"));
    stage.sends(prompt("c", "/nothing here"));
    let refused = |id: &str, why: &str| json!({"kind": "refused", "id": id, "why": why});
    let all = [
        refused("a", "no such skill"),
        refused("b", "terminal"),
        refused("c", "unknown"),
    ];
    let mut told = stage.heard();
    told.retain(|one| one["kind"] == "refused");
    assert_eq!(told, all);

    // A path is a prompt like any other.
    stage.sends(prompt("e", "/etc/hosts is wrong"));
    let sent = stage.called("turn/start").unwrap();
    assert_eq!(sent["params"]["input"][0]["text"], "/etc/hosts is wrong");
}

#[test]
fn a_stop_ends_the_turn_that_runs() {
    let mut stage = Stage::ready();
    stage.sends(json!({"do": "stop"}));
    assert!(stage.called("turn/interrupt").is_none());
    stage.turn("t1");
    stage.sends(json!({"do": "stop"}));
    let sent = stage.answers("turn/interrupt", "result", json!({}));
    assert_eq!(sent["turnId"], "t1");
    stage.says("turn/completed", json!({"terminal": "cancelled"}));
    assert_eq!(stage.heard().pop().unwrap()["stopped"], true);
    stage.turn("t2");
    let failed = json!({"terminal": "failed", "error": {"message": "no credit"}});
    stage.says("turn/completed", failed);
    assert_eq!(stage.heard().pop().unwrap()["failed"], "no credit");
}

#[test]
fn a_turn_that_runs_when_it_is_joined_is_told_from_its_start() {
    let old = json!({"itemId": "o", "kind": "userMessage", "turnId": "t0", "text": "Old"});
    let new = json!({"itemId": "n", "kind": "userMessage", "turnId": "t1", "text": "New"});
    let words = json!({"itemId": "m", "kind": "agentMessage", "turnId": "t1", "text": "Half", "status": "inProgress"});
    let open = json!({"approvals": [shell("a", 0)], "userInputs": []});
    let about = json!({"activeTurnId": "t1"});
    let stage = Stage::joined(about, json!([old, new, words]), open);
    let all = stage.heard();
    assert_eq!(
        kinds(&all),
        ["before", "model", "start", "said", "text", "ask"]
    );
    assert_eq!(all[0]["all"], json!([{"from": "terminal", "text": "Old"}]));
    assert_eq!(
        (&all[3]["text"], &all[4]["add"]),
        (&json!("New"), &json!("Half"))
    );
}

#[test]
fn it_follows_a_session_that_began_since() {
    let row = |id: &str, label: &str| Row {
        session_id: id.into(),
        workspace_label: label.into(),
        opened_by: "tui".into(),
        attachable: true,
        side_of: None,
    };
    let mut rows = vec![row("1", "shop"), row("2", "else"), row("3", "shop")];
    let mut side = row("4", "shop");
    side.side_of = Some("3".into());
    let mut run = row("5", "shop");
    run.opened_by = "exec".into();
    let mut shut = row("6", "shop");
    shut.attachable = false;
    rows.extend([side, run, shut]);
    let before = BTreeSet::from(["1".to_owned()]);
    let found: Vec<_> = next(&rows, &before, "shop")
        .iter()
        .map(|row| &*row.session_id)
        .collect();
    assert_eq!(found, ["3", "2"]);
}

#[test]
fn two_terminals_never_follow_one_session() {
    let home = crate::testing::Scratch::new("remote-muse");
    let first = Claim::take(home.path(), "one").unwrap();
    assert!(Claim::take(home.path(), "one").is_none());
    assert!(Claim::take(home.path(), "two").is_some());
    drop(first);
    assert!(Claim::take(home.path(), "one").is_some());
    let left = fs::read_dir(home.path().join("login/remote-muse")).unwrap();
    assert_eq!(left.count(), 0);
}

#[test]
fn a_claim_on_a_file_that_was_removed_meanwhile_holds_nothing() {
    let home = crate::testing::Scratch::new("remote-muse-race");
    let path = home.path().join("one");
    let open = |path: &Path| {
        let mut options = private();
        options.read(true).write(true).create(true).truncate(false);
        options.open(path)
    };
    let mut first = Claim::hold(path.clone(), open);
    let mut opened = 0;
    // The second opens the file, and the first is over before it has the lock.
    let second = Claim::hold(path.clone(), |path| {
        let file = open(path);
        opened += 1;
        drop(first.take());
        file
    });
    assert!(second.is_some() && opened == 2);
    // A third finds the file that the second one holds.
    assert!(Claim::hold(path.clone(), open).is_none());
    drop(second);
    assert!(!path.exists());
}

#[test]
fn a_shorter_context_is_work_with_an_end() {
    let mut stage = Stage::ready();
    stage.sends(prompt("a", "/compact keep the plan"));
    let sent = stage.answers("session/compact", "result", json!({"status": "accepted"}));
    let about = (&sent["instructions"], &sent["ifBusy"]);
    assert_eq!(about, (&json!("keep the plan"), &json!("queue")));
    let one = json!({"itemId": "c", "kind": "compaction", "status": "inProgress"});
    stage.item("started", one);
    let one = json!({"itemId": "c", "kind": "compaction", "outcome": "compacted"});
    stage.item("completed", one.clone());
    let all = stage.heard();
    assert_eq!(
        kinds(&all),
        ["said", "start", "start", "tool", "done", "end"]
    );
    assert_eq!(
        (&all[2]["begun"], &all[4]["ok"]),
        (&json!("a"), &json!(true))
    );
    // One that Muse makes in a turn ends nothing.
    stage.turn("t1");
    stage.item("completed", one);
    assert_eq!(kinds(&stage.heard()), ["start", "tool", "done"]);

    stage.sends(prompt("b", "/compact"));
    let noop = json!({"status": "noop", "reason": "no_compactable_history"});
    let sent = stage.answers("session/compact", "result", noop);
    assert!(sent.get("instructions").is_none());
    let last = stage.heard().pop().unwrap();
    assert_eq!(
        (&last["kind"], &last["why"]),
        (&json!("refused"), &json!("no_compactable_history"))
    );
}

#[test]
fn it_goes_along_with_its_terminal_and_with_no_other() {
    let mut stage = Stage::ready();
    let read = |status: &str| json!({"session": {"status": status}});
    stage.talk.look_at("two").unwrap();
    let asked = stage.answers("session/read", "result", read("notLoaded"));
    assert_eq!(
        (&asked["sessionId"], &stage.talk.moved),
        (&json!("two"), &None)
    );
    stage.talk.look_at("three").unwrap();
    stage.answers("session/read", "result", read("idle"));
    assert_eq!(stage.talk.moved.as_deref(), Some("three"));
    // What another session does is not this one's.
    stage.says("turn/started", json!({"sessionId": "three", "turnId": "t"}));
    assert!(stage.heard().is_empty());
}

#[test]
fn what_was_before_the_running_turn_is_told_first() {
    let items = json!([
        {"kind": "userMessage", "turnId": "t0", "itemId": "a", "text": "Fix it"},
        {"kind": "toolCall", "turnId": "t0", "itemId": "b", "tool": "shell", "status": "completed",
            "args": r#"{"command": "make"}"#, "visibleOutput": "ok"},
        {"kind": "agentMessage", "turnId": "t0", "itemId": "c", "text": "Done."},
        {"kind": "userMessage", "turnId": "t1", "itemId": "d", "text": "More"},
    ]);
    let stage = Stage::joined(json!({"activeTurnId": "t1"}), items, json!({}));
    let heard = stage.heard();
    assert_eq!(
        heard[0],
        json!({"kind": "before", "all": [
            {"from": "terminal", "text": "Fix it"},
            {"tool": "shell", "detail": "make", "output": "ok", "ok": true},
            {"from": "agent", "text": "Done."},
        ]})
    );
    let rest: Vec<_> = heard[1..].iter().map(|one| &one["kind"]).collect();
    assert_eq!(rest, ["model", "start", "said"]);
}
