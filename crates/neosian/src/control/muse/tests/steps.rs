//! One yes, and the steps of a command that it is for.

use super::*;

#[test]
fn one_yes_goes_through_every_step_and_never_beyond_this_once() {
    let mut stage = Stage::ready();
    stage.turn("t1");
    stage.says("approval/requested", shell("a", 0));
    // A host may say it a second time, as a request.
    stage.says("approval/request", shell("a", 0));
    let all = stage.heard();
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(
        (&all[1]["id"], &all[1]["detail"]),
        (&json!("muse-a"), &json!("touch a && ls"))
    );
    stage.sends(answer("muse-a", true));
    stage.sends(answer("muse-a", false)); // Only the first one counts.
    let mut command = Value::Null;
    for step in 0..2 {
        let found = json!({"approvals": [shell("b", 9), shell("a", step)]});
        stage.answers("approval/listPending", "result", found);
        let sent = stage.answers("approval/decide", "result", json!({"terminal": step == 1}));
        assert_eq!(
            (&sent["approvalId"], &sent["choiceId"]),
            (&json!("a"), &json!("yes"))
        );
        assert_eq!(sent["requirementId"], step);
        command = sent["commandId"].clone();
    }
    assert!(stage.called("approval/listPending").is_none());
    stage.says(
        "approval/resolved",
        json!({"approvalId": "a", "decidedByCommandId": command}),
    );
    let told = json!({"kind": "answered", "id": "muse-a", "by": "remote", "allow": true});
    let all = stage.heard();
    assert!(
        all.iter().any(|one| told
            .as_object()
            .unwrap()
            .iter()
            .all(|(key, value)| one[key] == *value)),
        "{all:?}"
    );
}

#[test]
fn an_answer_at_the_terminal_comes_first() {
    let mut stage = Stage::ready();
    stage.turn("t1");
    stage.says("approval/requested", shell("a", 0));
    stage.sends(answer("muse-a", false));
    stage.answers("approval/listPending", "result", json!({"approvals": []}));
    assert!(stage.called("approval/decide").is_none());
    stage.says(
        "approval/resolved",
        json!({"approvalId": "a", "decidedByCommandId": "theirs"}),
    );
    let all = stage.heard();
    assert_eq!(all.last().unwrap()["by"], "elsewhere");
}

#[test]
fn what_only_the_terminal_can_allow_stands() {
    let mut stage = Stage::ready();
    stage.turn("t1");
    let mut takeover = shell("a", 0);
    takeover["availableChoices"]
        .as_array_mut()
        .unwrap()
        .remove(1);
    stage.says("approval/requested", takeover.clone());
    stage.sends(answer("muse-a", true));
    stage.answers(
        "approval/listPending",
        "result",
        json!({"approvals": [takeover]}),
    );
    assert!(stage.called("approval/decide").is_none());
    let last = stage.heard().pop().unwrap();
    assert_eq!(
        (&last["kind"], &last["id"], &last["instead"]),
        (&json!("ask"), &json!("muse-a#1"), &json!("muse-a"))
    );
    assert_eq!(last["why"], "This can be answered only at the terminal.");
}

#[test]
fn a_yes_is_not_for_a_step_that_the_page_did_not_show() {
    let mut stage = Stage::ready();
    stage.turn("t1");
    stage.says("approval/requested", shell("a", 0));
    stage.sends(answer("muse-a", true));
    let mut other = shell("a", 1);
    other["subject"]["command"] = json!("rm -r /");
    let found = json!({"approvals": [other]});
    stage.answers("approval/listPending", "result", found.clone());
    assert!(stage.called("approval/decide").is_none());
    let last = stage.heard().pop().unwrap();
    assert_eq!(
        (&last["id"], &last["detail"]),
        (&json!("muse-a#1"), &json!("rm -r /"))
    );
    // Another yes to the first question does nothing; one to this does.
    stage.sends(answer("muse-a", true));
    assert!(stage.called("approval/listPending").is_none());
    stage.sends(answer("muse-a#1", true));
    stage.answers("approval/listPending", "result", found);
    let sent = stage.answers("approval/decide", "result", json!({"terminal": true}));
    assert_eq!(sent["requirementId"], 1);
    // A no needs no such look: it ends whatever is asked.
    stage.says("approval/requested", shell("b", 0));
    stage.sends(answer("muse-b", false));
    let mut other = shell("b", 1);
    other["subject"]["kind"] = json!("newer");
    let found = json!({"approvals": [other]});
    stage.answers("approval/listPending", "result", found);
    assert_eq!(
        stage.called("approval/decide").unwrap()["params"]["choiceId"],
        "no"
    );
}

#[test]
fn once_it_is_turned_off_no_further_step_is_allowed() {
    let mut stage = Stage::ready();
    stage.turn("t1");
    stage.says("approval/requested", shell("a", 0));
    stage.sends(answer("muse-a", true));
    stage.sends(json!({"event": "stopped", "reason": "off"}));
    let found = json!({"approvals": [shell("a", 0)]});
    stage.answers("approval/listPending", "result", found);
    assert!(stage.called("approval/decide").is_none());
}
