//! A prompt that the person wants in the work that runs.

use super::*;

#[test]
fn a_prompt_goes_into_the_turn_that_runs_when_the_person_wants_it() {
    let (mut stage, page) = Stage::ready();
    let now = |id: &str, text: &str| {
        let mut prompt = prompt(id, text);
        prompt["now"] = json!(true);
        prompt
    };
    stage.turn("t1");
    stage.sends(&page, &prompt("p", "Then this"));
    stage.sends(&page, &now("q", "Skip the docs"));
    let call = stage.answers("turn/steer", "result", json!({"turnId": "t1"}));
    assert_eq!(
        (&call["expectedTurnId"], &call["clientUserMessageId"]),
        (&json!("t1"), &json!("q"))
    );
    assert_eq!(call["input"][0]["text"], "Skip the docs");
    heard(&page);
    let mut read = typed("Skip the docs");
    read["clientId"] = json!("q");
    stage.item("started", read);
    assert_eq!(heard(&page), [json!({"kind": "start", "begun": "q"})]);

    // A turn that takes nothing, or one that is over: it comes next.
    stage.sends(&page, &now("r", "And this"));
    let error = json!({"message": "the active turn cannot be steered"});
    stage.answers("turn/steer", "error", error);
    assert!(stage.nothing_sent());
    stage.ends("t1", "completed");
    let call = stage.answers("turn/start", "result", json!({"turn": {"id": "t2"}}));
    assert_eq!(call["clientUserMessageId"], "r");
    // Where nothing runs it begins a turn.
    stage.turn("t2");
    stage.ends("t2", "completed");
    stage.answers("turn/start", "result", json!({"turn": {"id": "t3"}}));
    stage.turn("t3");
    stage.ends("t3", "completed");
    stage.sends(&page, &now("s", "Now"));
    assert!(stage.called("turn/start").is_some());
}
