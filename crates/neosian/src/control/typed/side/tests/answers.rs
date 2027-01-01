//! Questions and stops: what is pressed for them, and when nothing is.

use super::*;

fn id(event: &Value) -> String {
    event["id"].as_str().unwrap().to_owned()
}

#[test]
fn a_question_is_answered_by_its_key_once_it_stood_a_while() {
    for (allow, key) in [(true, "1"), (false, "3")] {
        let mut trial = Trial::of(Kind::Vibe);
        let ask = trial.asked();
        let stood = Instant::now();
        assert_eq!(
            (&ask["detail"], &ask["long"]),
            (&json!(COMMAND), &json!(false))
        );
        trial.answer(&id(&ask), allow);
        assert!(trial.window.typed().is_empty());
        let given = trial.until("answered");
        assert!(stood.elapsed() >= TIMES.stands / 2);
        assert_eq!(
            (&given["by"], &given["allow"]),
            (&json!("remote"), &json!(allow))
        );
        assert_eq!(trial.window.typed(), [key]);
    }
}

#[test]
fn an_answer_of_the_page_stays_its_own_when_the_program_is_fast() {
    let mut trial = Trial::of(Kind::Vibe);
    let ask = trial.asked();
    trial.answer(&id(&ask), true);
    while trial.window.typed().is_empty() {
        trial.side.step();
    }
    // All of it is there before the next look.
    for event in ["post_tool", "post_agent"] {
        let done = json!({"hook_event_name": event, "tool_call_id": "call 1",
            "tool_status": "success", "tool_output": {"stdout": "one"}});
        let Value::Object(mut done) = done else {
            panic!()
        };
        done.insert("session_id".into(), "01a2".into());
        trial.hooks.send(done.into()).unwrap();
    }
    trial
        .window
        .change(|made| made.shows = Shows::Asks(COMMAND));
    trial.side.step();
    let told = trial.all();
    let kinds: Vec<_> = told.iter().filter_map(|one| one["kind"].as_str()).collect();
    assert_eq!(kinds, ["answered", "done", "end"]);
    assert_eq!(
        (&told[0]["by"], &told[0]["allow"]),
        (&json!("remote"), &json!(true))
    );
    // It only stands a moment longer. If it does not go, it is another one.
    let stood = Instant::now();
    let other = trial.until("ask");
    assert!(stood.elapsed() >= TIMES.draws / 2);
    assert_eq!(
        (&other["instead"], other["detail"] != ask["detail"]),
        (&Value::Null, true)
    );
}

#[test]
fn an_answer_counts_only_for_the_question_it_was_given_to() {
    let mut trial = Trial::of(Kind::Vibe);
    let first = trial.asked();
    trial.call("call 2", "rm -r all", 1);
    trial.answer(&id(&first), true);
    // Right then the person allowed it in the window, and the next one stands there.
    trial
        .window
        .change(|made| made.shows = Shows::Asks("rm -r all"));
    assert_eq!(trial.until("answered")["by"], "elsewhere");
    let second = trial.until("ask");
    assert_eq!(second["detail"], "rm -r all");
    trial.answer(&id(&first), true);
    trial.goes_on(TIMES.stands * 3);
    assert!(trial.window.typed().is_empty());
}

#[test]
fn a_key_that_the_program_did_not_take_leads_to_a_new_question() {
    let mut trial = Trial::of(Kind::Vibe);
    let first = trial.asked();
    trial.window.change(|made| made.deaf = true);
    trial.answer(&id(&first), true);
    let second = trial.until("ask");
    assert_eq!(second["instead"], first["id"]);
    assert_eq!(trial.window.typed(), ["1"]);
    trial.window.change(|made| made.deaf = false);
    trial.answer(&id(&first), true);
    trial.goes_on(TIMES.stands * 3);
    assert!(trial.window.typed().is_empty());
    trial.answer(&id(&second), false);
    assert_eq!(trial.until("answered")["allow"], false);
}

#[test]
fn two_calls_that_look_the_same_can_only_be_refused() {
    let mut trial = Trial::of(Kind::Vibe);
    trial.window.change(|made| made.shows = Shows::Work);
    trial.begins("Go");
    trial.call("call 1", COMMAND, 1);
    trial.call("call 2", COMMAND, 2);
    trial
        .window
        .change(|made| made.shows = Shows::Asks(COMMAND));
    let ask = trial.until("ask");
    assert_eq!(ask["long"], true);
    trial.answer(&id(&ask), true);
    let again = trial.until("ask");
    assert!(trial.window.typed().is_empty());
    trial.answer(&id(&again), false);
    trial.until("answered");
    assert_eq!(trial.window.typed(), ["3"]);
}

#[test]
fn a_call_that_hides_behind_another_can_only_be_refused() {
    // Each begins on the screen like `COMMAND`, which waits too, or cannot be followed.
    let line = format!("rm -r x; : {} Requesting", "─".repeat(12));
    let all = [
        line.as_str(),
        "sleep 20 &&\techo one\nrm -r x",
        "rm -r x\r\x1b[1Asleep 20 && echo one",
    ];
    for other in all {
        let mut trial = Trial::of(Kind::Vibe);
        trial.window.change(|made| made.shows = Shows::Work);
        trial.begins("Go");
        trial.call("call 1", COMMAND, 1);
        trial.call("call 2", other, 1);
        trial
            .window
            .change(|made| made.shows = Shows::Asks(COMMAND));
        assert_eq!(trial.until("ask")["long"], true);
    }
    // It may come after the question was shown.
    let mut trial = Trial::of(Kind::Vibe);
    let ask = trial.asked();
    trial.call("call 2", all[1], 1);
    trial.answer(&id(&ask), true);
    assert_eq!(trial.until("ask")["long"], true);
    assert!(trial.window.typed().is_empty());
}

#[test]
fn nothing_is_pressed_right_after_the_person_did() {
    let mut trial = Trial::of(Kind::Vibe);
    let ask = trial.asked();
    trial.goes_on(TIMES.stands);
    trial
        .window
        .change(|made| made.pressed = Some(Instant::now()));
    let before = Instant::now();
    trial.answer(&id(&ask), true);
    trial.until("answered");
    assert!(before.elapsed() >= TIMES.apart);
}

#[test]
fn a_question_that_no_call_fits_shows_what_stands_there() {
    let mut trial = Trial::of(Kind::Vibe);
    trial
        .window
        .change(|made| made.shows = Shows::Asks("curl example.com"));
    let ask = trial.until("ask");
    assert_eq!(ask["long"], true);
    assert!(ask["detail"].as_str().unwrap().contains("curl example.com"));
}

#[test]
fn a_stop_is_pressed_only_while_something_runs() {
    let mut trial = Trial::of(Kind::Vibe);
    trial.order(json!({"do": "stop"}));
    trial.goes_on(TIMES.again * 2);
    assert!(trial.window.typed().is_empty());

    trial.window.change(|made| made.shows = Shows::Work);
    trial.begins("Go");
    trial.order(json!({"do": "stop"}));
    trial.window.change(|made| made.shows = Shows::Rest);
    // No hook says it.
    let end = trial.until("end");
    assert_eq!(
        (&end["stopped"], &end["failed"]),
        (&json!(true), &Value::Null)
    );
    assert_eq!(trial.window.typed(), ["\x1b"]);
}

#[test]
fn a_prompt_that_vibe_gives_back_is_taken_away_but_no_draft() {
    for (field, left) in [("Go\non\n\nand on", ""), ("half a", "half a")] {
        let mut trial = Trial::of(Kind::Vibe);
        trial.window.change(|made| made.shows = Shows::Work);
        trial.begins("Go\non\n\nand on");
        trial.order(json!({"do": "stop"}));
        trial.window.change(|made| {
            made.shows = Shows::Rest;
            made.field = field.into();
        });
        assert_eq!(trial.until("end")["stopped"], true);
        assert_eq!(trial.window.1.lock().unwrap().field, left);
    }
    // Stopped in the window, it is for the person there.
    let mut trial = Trial::of(Kind::Vibe);
    trial.window.change(|made| made.shows = Shows::Work);
    trial.begins("Go");
    trial.window.change(|made| {
        made.shows = Shows::Rest;
        made.field = "Go".into();
    });
    assert_eq!(trial.until("end")["stopped"], true);
    assert!(trial.window.typed().is_empty());
}

#[test]
fn a_stop_says_no_to_the_question_that_stands_there() {
    let mut trial = Trial::of(Kind::Vibe);
    trial.asked();
    trial.order(json!({"do": "stop"}));
    let given = trial.until("answered");
    assert_eq!(
        (&given["by"], &given["allow"]),
        (&json!("remote"), &json!(false))
    );
    trial.goes_on(TIMES.again * 2);
    let typed = trial.window.typed();
    assert_eq!(typed[..2], ["3", "\x1b"]);
}
