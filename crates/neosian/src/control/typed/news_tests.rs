//! The payloads are those of real sessions of Vibe 3.2.10 and agy 1.6.7 on 2027-01-01,
//! without what neosian does not read and with other names of folders.

use serde_json::json;

use super::*;

fn told(kind: Kind, given: &Value) -> Vec<News> {
    read(kind, given).unwrap().news
}

#[test]
fn a_turn_of_vibe_is_told_from_the_prompt_to_the_end() {
    let of = |rest: Value| {
        let mut all = json!({"session_id": "01a2", "parent_session_id": null});
        let all_of_it = all.as_object_mut().unwrap();
        all_of_it.extend(rest.as_object().unwrap().clone());
        all
    };
    let begun = of(json!({"hook_event_name": "session_start", "model": "mistral-5-0-flash"}));
    let said = read(Kind::Vibe, &begun).unwrap();
    assert_eq!(
        (&*said.session, said.child, said.over),
        ("01a2", false, false)
    );
    assert_eq!(said.news, [News::Model("mistral-5-0-flash".into())]);

    let mut prompt = of(json!({"hook_event_name": "pre_agent", "input_kind": "user",
        "prompt": "Say done"}));
    for person in [true, false] {
        let text = "Say done".into();
        assert_eq!(told(Kind::Vibe, &prompt), [News::Prompt { text, person }]);
        prompt["input_kind"] = "notification".into();
    }

    let call = json!({"timeout": 120, "command": "echo one"});
    let tool = of(
        json!({"hook_event_name": "pre_tool", "tool_name": "file_system.bash",
        "tool_call_id": "6kK", "tool_input": call}),
    );
    let (id, name) = ("6kK".to_owned(), "bash".to_owned());
    let input = call.clone();
    assert_eq!(told(Kind::Vibe, &tool), [News::Tool { id, name, input }]);

    let done = |status: &str, output: Value, text: &str, error: &str| {
        let given = of(
            json!({"hook_event_name": "post_tool", "tool_call_id": "6kK",
            "tool_status": status, "tool_output": output, "tool_output_text": text,
            "tool_error": error}),
        );
        match told(Kind::Vibe, &given).remove(0) {
            News::Done { ok, output, .. } => (ok, output),
            other => panic!("{other:?}"),
        }
    };
    let both = json!({"returncode": 0, "stdout": "one", "stderr": "two"});
    assert_eq!(
        done("success", both, "stdout: one", ""),
        (true, "one\ntwo".into())
    );
    let read = json!({"content": "alpha"});
    assert_eq!(done("success", read, "alpha", ""), (true, "alpha".into()));
    let no = "Tool execution denied by approval callback";
    assert_eq!(done("failure", Value::Null, no, no), (false, no.into()));

    let words = of(json!({"hook_event_name": "post_llm", "response_text": "done"}));
    assert_eq!(told(Kind::Vibe, &words), [News::Words("done".into())]);
    let end = of(json!({"hook_event_name": "post_agent", "response_text": "done"}));
    let (failed, left) = (None, false);
    assert_eq!(told(Kind::Vibe, &end), [News::End { failed, left }]);
    let failure = of(
        json!({"hook_event_name": "notification", "message": "No network",
        "notification_type": "turn_failed"}),
    );
    let failed = Some("No network".into());
    assert_eq!(told(Kind::Vibe, &failure), [News::End { failed, left }]);
    let over = of(json!({"hook_event_name": "session_end", "reason": "exit"}));
    assert!(super::read(Kind::Vibe, &over).unwrap().over);

    // What it does not know, and a turn that only ended, tell nothing.
    for rest in [
        json!({"hook_event_name": "notification", "notification_type": "turn_completed"}),
        json!({"hook_event_name": "a_new_one"}),
        json!({}),
    ] {
        assert_eq!(super::read(Kind::Vibe, &of(rest)), None);
    }
    let mut child = tool;
    child["parent_session_id"] = "01a1".into();
    assert!(super::read(Kind::Vibe, &child).unwrap().child);
}

#[test]
fn a_turn_of_antigravity_is_told_from_the_prompt_to_the_end() {
    let of = |event: &str, rest: Value| {
        let mut all = json!({"hookEventName": event, "conversationId": "98cb",
            "rootConversationId": "98cb", "transcriptPath": "/home/ada/t.jsonl",
            "lastUserInput": "Say done", "modelName": "gemini-4-neon-xhigh"});
        let all_of_it = all.as_object_mut().unwrap();
        all_of_it.extend(rest.as_object().unwrap().clone());
        all
    };
    let model = || News::Model("gemini-4-neon-xhigh".into());
    let begun = of(
        "PreInvocation",
        json!({"invocationNum": 0, "initialNumSteps": 4}),
    );
    let said = read(Kind::Agy, &begun).unwrap();
    assert_eq!(
        (&*said.session, said.child, said.steps),
        ("98cb", false, Some(4))
    );
    assert_eq!(said.transcript, "/home/ada/t.jsonl");
    let text = "Say done".into();
    let person = true;
    assert_eq!(said.news, [model(), News::Prompt { text, person }]);
    // Each answer of the model is one. Only the first begins a turn.
    let more = of(
        "PreInvocation",
        json!({"invocationNum": 1, "initialNumSteps": 6}),
    );
    let said = read(Kind::Agy, &more).unwrap();
    assert_eq!((said.steps, said.news), (None, vec![model()]));

    let args = json!({"CommandLine": "echo one", "toolSummary": "Echo one"});
    let call = json!({"id": "call_1", "name": "run_command", "args": args});
    let tool = of("PreToolUse", json!({"stepIdx": 3, "toolCall": call}));
    let (id, name, input) = ("call_1".into(), "run_command".into(), args);
    assert_eq!(
        told(Kind::Agy, &tool),
        [model(), News::Tool { id, name, input }]
    );
    for (error, ok, output) in [("", true, "one"), ("User declined", false, "User declined")] {
        let given = json!({"toolCall": call, "error": error, "result": "one"});
        let (id, output) = ("call_1".into(), output.into());
        let done = News::Done { id, ok, output };
        assert_eq!(told(Kind::Agy, &of("PostToolUse", given)), [model(), done]);
    }
    for (idle, error, left, failed) in [
        (true, "", false, None),
        (false, "", true, None),
        (true, "No network", false, Some("No network".to_owned())),
    ] {
        let given = json!({"fullyIdle": idle, "error": error});
        let end = News::End { failed, left };
        assert_eq!(told(Kind::Agy, &of("Stop", given)), [model(), end]);
    }
    let child = of(
        "PreToolUse",
        json!({"rootConversationId": "other", "toolCall": call}),
    );
    assert!(read(Kind::Agy, &child).unwrap().child);
    assert_eq!(read(Kind::Agy, &of("ANewOne", json!({}))), None);
}

#[test]
fn a_question_says_everything_that_decides() {
    let folder = Path::new("/home/ada/demo");
    let run = json!({"CommandLine": "echo one", "WaitMsBeforeAsync": 5000,
        "toolSummary": "Echo one"});
    let (ask, about) = question("run_command", &run, folder);
    assert_eq!(about, About::Command("echo one".into()));
    assert_eq!((&*ask.detail, &*ask.why), ("echo one", "Echo one"));
    assert_eq!(ask.more, "WaitMsBeforeAsync: 5000");

    let edit = json!({"file_path": "/home/ada/demo/note.txt", "old_string": "beta",
        "new_string": "gamma", "replace_all": false});
    let (ask, about) = question("edit", &edit, folder);
    assert_eq!(about, About::File("/home/ada/demo/note.txt".into()));
    assert_eq!(ask.detail, "note.txt");
    assert_eq!(
        (ask.before.as_deref(), ask.change.as_deref()),
        (Some("beta"), Some("gamma"))
    );
    assert_eq!(ask.more, "replace_all: false");

    // Two settings that mean the same: none of them is lost.
    let both = json!({"command": "echo one", "CommandLine": "echo two"});
    let (ask, _) = question("bash", &both, folder);
    assert_eq!(
        (&*ask.detail, &*ask.more),
        ("echo one", "CommandLine: echo two")
    );
    let (ask, about) = question("fetch", &json!({"url": "https://example.com"}), folder);
    assert_eq!((&*ask.detail, about), ("https://example.com", About::Other));
}
