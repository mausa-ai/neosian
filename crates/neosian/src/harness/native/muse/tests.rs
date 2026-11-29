//! Muse Code's stream as the record reads it (X6b), with lines trimmed
//! from Muse 1.4.25's live captures (record/investigation-2026-11-29/
//! streams/muse-readonly.jsonl and muse-bad-model.jsonl).

use serde_json::{Value, json};

use super::super::Said;
use super::Reader;

const S: &str = "5eab6b3f-d0af-49c3-9c0c-a9b47c2c8ebe";

fn line(kind: &str, id: &str, payload_type: &str, payload: Value) -> Value {
    json!({"schema_version": 1, "stream": {"kind": kind, "id": id}, "payload_type": payload_type, "payload": payload})
}

fn turn() -> Vec<Value> {
    vec![
        line(
            "session",
            S,
            "runtime.command.accepted",
            json!({"command_kind": "turn.submit"}),
        ),
        line(
            "session",
            S,
            "turn.input.user",
            json!({"prompt": "Read note.txt"}),
        ),
        line(
            "session",
            S,
            "tool.result",
            json!({"call_id": "call_01", "text": "Read text file `note.txt`.\n1|banana split", "correlation_facts": {"tool_name": "read_file", "outcome": "success"}}),
        ),
        line("exec.usage", S, "run.usage", json!({"calls": 2})),
        line(
            "session",
            S,
            "run.terminal.completed",
            json!({"terminal": "completed", "text": "banana", "reason": null}),
        ),
    ]
}

fn read(lines: &[Value]) -> Vec<Said> {
    let mut reader = Reader::default();
    lines
        .iter()
        .flat_map(|l| reader.line(l.as_object().unwrap()))
        .collect()
}

#[test]
fn a_completed_terminal_closes_the_turn_with_its_tool_result() {
    let said = read(&turn());
    assert_eq!(said[0], Said::Session(S.into()));
    assert!(
        matches!(&said[1], Said::Tool { id: Some(id), name, input, response }
        if id == "call_01" && name == "read_file" && *input == json!({}) && response["outcome"] == "success")
    );
    assert_eq!(said[2..], [Said::Answer("banana".into()), Said::Completed]);
}

#[test]
fn a_failed_or_missing_terminal_or_another_session_never_completes() {
    let mut failed = turn();
    failed[4] = line(
        "session",
        S,
        "run.terminal.failed",
        json!({"terminal": "failed", "text": "", "reason": "model `x` does not exist"}),
    );
    assert_eq!(read(&failed).last(), Some(&Said::Failed));
    let mut open = turn();
    open.pop();
    assert!(!read(&open).contains(&Said::Completed));
    let mut other = turn();
    other[3]["stream"]["id"] = json!("01a22601-18c9-7eb1-bb12-c182e2fb1bc5");
    assert_eq!(read(&other).last(), Some(&Said::Failed));
}
