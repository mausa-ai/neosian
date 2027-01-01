use super::{ANSWER, Given, Kept, MANY, ONE, b64, sha256, weight};
use std::time::Instant;

use serde_json::{Value, json};

fn state(kept: &Kept) -> String {
    kept.shown()["state"].as_str().unwrap().to_owned()
}

fn take(kept: &mut Kept, event: &Value) {
    kept.take(&event.to_string());
}

/// Answer a question as the page that showed it does.
fn answer(kept: &mut Kept, id: &str, allow: bool) -> Option<bool> {
    let shows = |event: &&String| {
        let event: Value = serde_json::from_str(event).unwrap();
        event["kind"] == "ask" && event["id"] == id
    };
    let of = kept.events.iter().rev().find(shows);
    let of = b64(&sha256(of.map_or("", |event| event).as_bytes()));
    kept.answer(id, &of, allow)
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
    assert_eq!(
        about,
        r#"{"folder":"shop","model":"opus","files":true,"back":true,"now":true}"#
    );
    kept.session = Some("w-1".into());
    let about = kept.shown()["about"].as_str().unwrap().to_owned();
    assert_eq!(
        about,
        r#"{"folder":"shop","model":"opus","files":true,"back":true,"now":true,"session":"w-1"}"#
    );
}

#[test]
fn a_prompt_runs_once_and_a_question_is_answered_once() {
    let mut kept = Kept::new("shop");
    assert!(kept.is_new("a") && !kept.is_new("a") && kept.is_new("b"));
    assert_eq!(answer(&mut kept, "1", true), None);
    take(
        &mut kept,
        &json!({"kind": "ask", "id": "1", "detail": "ls"}),
    );
    assert_eq!(answer(&mut kept, "1", true), Some(false));
    assert_eq!(answer(&mut kept, "1", true), None);
    take(
        &mut kept,
        &json!({"kind": "ask", "id": "2", "detail": "ls"}),
    );
    take(&mut kept, &json!({"kind": "end"}));
    assert_eq!(answer(&mut kept, "2", true), None);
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
    assert_eq!(answer(&mut kept, "1", true), None);
    assert_eq!(answer(&mut kept, "1", false), Some(false));
    take(&mut kept, &ask("2", "", json!([{"question": "Colour?"}])));
    assert_eq!(answer(&mut kept, "2", true), Some(true));
    // One that shows nothing, or of which the agent knows only a part.
    take(&mut kept, &ask("3", " ", Value::Null));
    let mut part = ask("4", "a.js", Value::Null);
    part["long"] = json!(true);
    take(&mut kept, &part);
    for id in ["3", "4"] {
        assert_eq!(answer(&mut kept, id, true), None);
        assert_eq!(answer(&mut kept, id, false), Some(false));
    }
}

#[test]
fn an_answer_counts_only_for_the_question_the_page_showed() {
    let mut kept = Kept::new("shop");
    let ask = |detail: &str| json!({"kind": "ask", "id": "1", "detail": detail});
    take(&mut kept, &ask("ls"));
    let of = |event: &str| b64(&sha256(event.as_bytes()));
    let shown = kept.events[0].clone();
    for other in ["", &shown, &of(&shown.replace("ls", "rm x"))] {
        assert_eq!(kept.answer("1", other, true), None);
        assert_eq!(kept.answer("1", other, false), None);
    }
    assert_eq!(kept.answer("1", &of(&shown), true), Some(false));
}

#[test]
fn turned_on_again_pages_begin_anew_and_have_it_all() {
    let mut kept = Kept::new("shop");
    take(&mut kept, &json!({"kind": "start"}));
    let run = kept.run.clone();
    kept.begin_again();
    assert_ne!(kept.run, run);
    assert_eq!(kept.after(Some(&run), 1).unwrap().events.len(), 1);
}

#[test]
fn a_question_that_is_asked_again_is_a_new_one() {
    let mut kept = Kept::new("shop");
    take(
        &mut kept,
        &json!({"kind": "ask", "id": "1", "detail": "ls"}),
    );
    assert_eq!(answer(&mut kept, "1", true), Some(false));
    take(
        &mut kept,
        &json!({"kind": "ask", "id": "1-1", "instead": "1", "detail": "rm x"}),
    );
    // An answer to the one before does not count for it.
    assert_eq!(answer(&mut kept, "1", true), None);
    assert_eq!(answer(&mut kept, "1-1", true), Some(false));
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

#[test]
fn nothing_is_too_heavy_to_be_given_out() {
    let deep = |text: &str| (0..60).fold(json!(text), |inner, _| json!({ "a": [inner] }));
    let many = |kind: &str, value: Value| {
        let mut event = json!({"kind": kind, "id": "7"});
        for number in 0..5_000 {
            event[format!("key {number}")] = value.clone();
        }
        event
    };
    let controls = "\u{1}\"\\\u{2028}".repeat(30_000);
    let mut heavy = vec![
        json!({"kind": "tool", "id": "7", "input": {"content": controls}}),
        json!({"kind": "tool", "id": "7", "input": deep(&controls)}),
        json!({"kind": "ask", "id": "7", "detail": "rm x", "more": {"b": deep(&controls)}}),
        json!({"kind": "ask", "id": "7", "detail": controls, "questions": [controls]}),
        json!({"kind": "done", "id": "7", "ok": true, (controls.clone()): 1}),
        many("tool", json!(controls[..60].to_owned())),
        many("ask", json!({"nested": vec!["\u{0}"; 9]})),
        many("said", json!(1.5)),
    ];
    // All its short texts together are too much.
    let mut wide = json!({"kind": "text", "id": "7"});
    for number in 0..40 {
        wide[format!("key {number}")] = json!(controls);
    }
    heavy.push(wide);
    let mut kept = Kept::new("shop");
    for event in &heavy {
        take(&mut kept, event);
        take(
            &mut kept,
            &json!({"kind": "text", "step": "1", "add": "next"}),
        );
    }
    let (run, mut after, mut given) = (kept.run.clone(), 0, vec![]);
    while let Some(next) = kept.after(Some(&run), after) {
        assert!(!next.events.is_empty() && next.events.len() <= MANY);
        after += next.events.len() as u64;
        given.extend(next.events);
    }
    assert_eq!(given.len(), 2 * heavy.len());
    assert!(given.iter().all(|event| weight(event) <= ONE));
    for (text, event) in given.iter().step_by(2).zip(&heavy) {
        let shown: Value = serde_json::from_str(text).unwrap();
        assert_eq!(
            (&shown["kind"], &shown["id"]),
            (&event["kind"], &json!("7"))
        );
        assert!(shown["at"].is_string());
        // A question that is not whole says so. The rest stays, where it is light.
        assert_eq!(
            shown.get("long"),
            (event["kind"] == "ask").then_some(&json!(true))
        );
        if event["kind"] == "done" {
            assert_eq!(shown["ok"], true);
        }
    }
    assert_eq!(answer(&mut kept, "7", true), None);
}

#[test]
fn what_was_before_comes_first_and_only_once() {
    let mut kept = Kept::new("shop");
    let long = "x".repeat(20_001);
    take(
        &mut kept,
        &json!({"kind": "before", "all": [
            {"at": "2026-12-31T09:00:00Z", "from": "terminal", "text": long},
            {"from": "agent", "text": long},
            {"tool": "Bash", "detail": "make", "output": long, "ok": false},
            {"from": "remote", "text": "Never from here"},
            {"from": "agent", "text": " "},
            7,
        ]}),
    );
    take(&mut kept, &json!({"kind": "start", "begun": null}));
    // Once a page counts the events, nothing can come before them.
    take(
        &mut kept,
        &json!({"kind": "before", "all": [{"from": "agent", "text": "Late"}]}),
    );
    let all = all(&kept);
    let kinds: Vec<_> = all
        .iter()
        .map(|one| one["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["before", "before", "before", "start"]);
    let long = |one: &Value, key: &str| one[key].as_str().unwrap().chars().count();
    assert_eq!(all[0]["at"], "2026-12-31T09:00:00Z");
    assert_eq!(
        (&all[1]["at"], &all[2]["ok"]),
        (&Value::Null, &json!(false))
    );
    assert_eq!(long(&all[0], "text"), 20_002);
    assert_eq!(
        (long(&all[1], "text"), long(&all[2], "output")),
        (6_002, 1_502)
    );
    // It says nothing of what the session does now.
    let mut quiet = Kept::new("shop");
    let asked = quiet.shown();
    take(
        &mut quiet,
        &json!({"kind": "before", "all": [{"from": "terminal", "text": "Hi"}]}),
    );
    assert_eq!(quiet.shown(), asked);
}

#[test]
fn the_newest_of_what_was_before_is_kept() {
    let mut kept = Kept::new("shop");
    let text = "x".repeat(5_990);
    let part = |n: u64| json!({"from": "agent", "text": format!("{n} {text}")});
    let parts: Vec<_> = (0..1_000).map(part).collect();
    take(&mut kept, &json!({"kind": "before", "all": parts}));
    let last: Value = serde_json::from_str(kept.events.back().unwrap()).unwrap();
    assert!(last["text"].as_str().unwrap().starts_with("999 "));
    assert!(kept.bytes <= 1024 * 1024 && kept.events.len() > 150);
    assert_eq!(kept.first, 1);
}

#[test]
fn what_was_attached_elsewhere_stands_with_its_prompt() {
    let mut file = std::io::Cursor::new(vec![]);
    let picture = image::RgbImage::new(90, 60);
    picture
        .write_to(&mut file, image::ImageFormat::Png)
        .unwrap();
    let data = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        file.into_inner(),
    );
    let mut kept = Kept::new("shop");
    take(
        &mut kept,
        &json!({"kind": "picture", "of": "1", "data": data}),
    );
    let with = json!([{"of": "1", "name": "sign-in\n.png"}, {"of": "2", "name": "plan.pdf"}]);
    let said = json!({"kind": "said", "id": null, "text": "Look", "from": "terminal",
        "later": false, "with": with, "files": [{"name": "made up"}]});
    take(&mut kept, &said);
    let event = all(&kept).pop().unwrap();
    assert_eq!(event.get("with"), None);
    assert_eq!(event["files"][0]["name"], "sign-in .png");
    assert_eq!(event["files"][0]["picture"]["width"], 90);
    assert_eq!(event["files"][1], json!({"name": "plan.pdf"}));
    // Without any it says nothing of files, whatever a plugin claims.
    take(
        &mut kept,
        &json!({"kind": "said", "text": "Go", "files": [1], "with": []}),
    );
    assert_eq!(all(&kept).pop().unwrap().get("files"), None);
}

#[test]
fn the_agent_is_busy_from_the_moment_it_is_given_a_prompt() {
    let mut kept = Kept::new("shop");
    assert!(!kept.is_busy());
    kept.handed("a");
    assert!(kept.is_busy());
    take(
        &mut kept,
        &json!({"kind": "refused", "id": "b", "why": "unknown"}),
    );
    assert!(kept.is_busy());
    take(
        &mut kept,
        &json!({"kind": "refused", "id": "a", "why": "unknown"}),
    );
    assert!(!kept.is_busy());
    kept.handed("b");
    take(&mut kept, &json!({"kind": "start", "begun": "b"}));
    assert!(kept.is_busy());
    take(&mut kept, &json!({"kind": "end"}));
    assert!(!kept.is_busy());
    // One that never begins holds up nothing for long.
    kept.handed = Some((
        "c".into(),
        Instant::now().checked_sub(super::BEGINS).unwrap(),
    ));
    assert!(!kept.is_busy());
}

#[test]
fn a_step_in_any_language_fits_the_list_once_it_is_sealed() {
    let mut kept = Kept::new("shop");
    take(&mut kept, &json!({"kind": "start"}));
    let (tool, detail) = ("\u{1f980}".repeat(200), "\u{1f980}\u{4e2d}".repeat(200));
    let step = json!({"kind": "tool", "id": "1", "tool": tool, "detail": detail});
    take(&mut kept, &step);
    let line = kept.doing().unwrap();
    assert!(crate::control::sealed::length(line.len()) <= 1_024);
    let said: Value = serde_json::from_str(line).unwrap();
    assert!(said["detail"].as_str().unwrap().chars().count() > 40);
}

#[test]
fn the_list_hears_the_newest_step_of_the_turn_that_runs() {
    let mut kept = Kept::new("shop");
    let heard = |kept: &Kept| {
        kept.doing()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
    };
    assert_eq!(heard(&kept), None);
    take(&mut kept, &json!({"kind": "start"}));
    take(
        &mut kept,
        &json!({"kind": "tool", "id": "1", "tool": "Bash", "detail": "npm test\nexit 0"}),
    );
    let step = json!({"tool": "Bash", "detail": "npm test exit 0"});
    assert_eq!(heard(&kept), Some(step.clone()));
    // It is over, and the agent thinks. Without the step the line would only flicker.
    take(&mut kept, &json!({"kind": "done", "id": "1", "ok": true}));
    assert_eq!(heard(&kept), Some(step.clone()));
    let asks = json!({"kind": "ask", "id": "2", "tool": "Question", "detail": "",
        "questions": [{"question": "Which page?", "options": []}]});
    take(&mut kept, &asks);
    assert_eq!(heard(&kept).unwrap()["detail"], "Which page?");
    take(&mut kept, &json!({"kind": "answered", "id": "1"}));
    assert_eq!(heard(&kept).unwrap()["detail"], "Which page?");
    take(&mut kept, &json!({"kind": "answered", "id": "2"}));
    assert_eq!(heard(&kept), Some(step));
    let long = "x".repeat(500);
    take(
        &mut kept,
        &json!({"kind": "tool", "id": "3", "tool": "Read", "detail": long}),
    );
    assert!(
        heard(&kept).unwrap()["detail"]
            .as_str()
            .unwrap()
            .chars()
            .count()
            <= 160
    );
    take(&mut kept, &json!({"kind": "end"}));
    assert_eq!(heard(&kept), None);
}
