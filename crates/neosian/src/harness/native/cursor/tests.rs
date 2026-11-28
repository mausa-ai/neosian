//! Cursor's stream as the record reads it (X5b), in the order and shapes
//! of the installed 2026.09.10-fd3934a print handler (source-derived).

use serde_json::{Value, json};

use super::super::Said;
use super::Reader;

const CHAT: &str = "0e6a1c2b-3f4d-4e5a-8b9c-0d1e2f3a4b5c";

fn init(chat: &str) -> Value {
    json!({"type": "system", "subtype": "init", "apiKeySource": "login", "cwd": "/w",
        "session_id": chat, "model": "Auto", "permissionMode": "default"})
}

fn call(subtype: &str, id: &str, chat: &str) -> Value {
    let mut value = json!({"args": {"path": "note.txt"}});
    if subtype == "completed" {
        value["result"] = json!({"success": {"content": "banana"}});
    }
    json!({"type": "tool_call", "subtype": subtype, "call_id": id,
        "tool_call": {"readToolCall": value}, "model_call_id": "m1",
        "session_id": chat, "timestamp_ms": 1})
}

fn result(chat: &str) -> Value {
    json!({"type": "result", "subtype": "success", "is_error": false, "duration_ms": 9,
        "result": "banana", "session_id": chat, "request_id": "r1"})
}

fn read(lines: &[Value]) -> Vec<Said> {
    let mut reader = Reader::default();
    lines
        .iter()
        .flat_map(|line| reader.line(line.as_object().unwrap()))
        .collect()
}

fn turn() -> Vec<Value> {
    vec![
        init(CHAT),
        json!({"type": "user", "message": {"role": "user",
            "content": [{"type": "text", "text": "q"}]}, "session_id": CHAT}),
        call("started", "c1", CHAT),
        call("completed", "c1", CHAT),
        json!({"type": "assistant", "message": {"role": "assistant",
            "content": [{"type": "text", "text": "banana"}]}, "session_id": CHAT}),
        result(CHAT),
    ]
}

#[test]
fn a_successful_result_closes_the_turn_with_its_tool_round() {
    assert_eq!(
        read(&turn()),
        vec![
            Said::Session(CHAT.into()),
            Said::Tool {
                id: Some("c1".into()),
                name: "readToolCall".into(),
                input: json!({"path": "note.txt"}),
                response: json!({"success": {"content": "banana"}}),
            },
            Said::Answer("banana".into()),
            Said::Completed,
        ]
    );
}

#[test]
fn no_result_a_changed_chat_or_an_odd_call_never_completes() {
    let mut unfinished = turn();
    unfinished.pop();
    assert!(!read(&unfinished).contains(&Said::Completed), "no result");
    let mut changed = turn();
    changed[5] = result("1f7b2d3c-4e5f-4a6b-9c8d-1e2f3a4b5c6d");
    assert_eq!(read(&changed).last(), Some(&Said::Failed), "another chat");
    let mut orphan = turn();
    orphan.remove(2);
    assert_eq!(read(&orphan).last(), Some(&Said::Failed), "no start");
    let mut open = turn();
    open.remove(3);
    assert_eq!(read(&open).last(), Some(&Said::Failed), "never completed");
    let mut odd = turn();
    odd[3]["tool_call"] = json!({"readToolCall": {"args": {}}, "other": {}});
    assert_eq!(read(&odd).last(), Some(&Said::Failed), "two members");
    let mut shapeless = turn();
    shapeless[3]["tool_call"]["readToolCall"]
        .as_object_mut()
        .unwrap()
        .remove("result");
    assert_eq!(
        read(&shapeless).last(),
        Some(&Said::Failed),
        "no result member"
    );
    let mut failed = turn();
    failed[5]["is_error"] = json!(true);
    assert_eq!(
        read(&failed).last(),
        Some(&Said::Failed),
        "a failure result"
    );
    let mut early = turn();
    early.remove(0);
    assert_eq!(read(&early).last(), Some(&Said::Failed), "no init");
}
