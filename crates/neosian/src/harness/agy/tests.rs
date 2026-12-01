//! Antigravity's plan, stdin line and display reading (X6a), against agy
//! 1.5.20's live captures (record/investigation-2026-11-29/streams/agy-*).

use std::path::Path;

use serde_json::Value;

use super::super::adapter::{Agent, Mode, Request, plan as adapter_plan};
use super::super::events::Event;

fn request<'a>(mode: Mode, resume: Option<&'a str>) -> Request<'a> {
    Request {
        agent: Agent::Agy,
        mode,
        model: Some("gemini-3.8-flash-low"),
        directory: Path::new("/h/work"),
        resume,
        new_session: "5eab6b3f-d0af-49c3-9c0c-a9b47c2c8ebe",
        private: Path::new("/tmp/neosian-harness-x"),
        codex_keys: &[],
        opencode_config: None,
        parent: None,
        server: None,
        codex_off: &[],
        confined: true,
        pi: None,
        child_home: None,
        memory: None,
    }
}

#[test]
fn both_modes_run_the_planned_argv_and_the_prompt_is_one_stdin_line() {
    let head = [
        "agy",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
    ];
    let read = adapter_plan(&request(Mode::ReadOnly, None)).unwrap();
    let deny = r#"{"permissions":{"deny":["write_file(*)","command(*)","mcp(*)","read_url(*)","execute_url(*)","download_url(*)"]}}"#;
    let tail = ["--settings", deny, "--model", "gemini-3.8-flash-low"];
    assert_eq!(read.argv, [&head[..], &tail[..]].concat());
    let write = adapter_plan(&request(Mode::Write, Some("6aa84135-411e"))).unwrap();
    let tail = [
        "--dangerously-skip-permissions",
        "--model",
        "gemini-3.8-flash-low",
        "--conversation",
        "6aa84135-411e",
    ];
    assert_eq!(write.argv, [&head[..], &tail[..]].concat());
    let off = (
        "AGY_CLI_DISABLE_AUTO_UPDATE".to_string(),
        "true".to_string(),
    );
    assert!(read.env.contains(&off) && write.env.contains(&off));
    let line = Agent::Agy.stdin(b"Read \"note.txt\"\nthen stop");
    assert!(line.ends_with(b"\n") && line.iter().filter(|b| **b == b'\n').count() == 1);
    let sent: Value = serde_json::from_slice(&line).unwrap();
    assert_eq!(sent["event"], "user");
    assert_eq!(sent["message"]["content"], "Read \"note.txt\"\nthen stop");
    assert_eq!(Agent::Vibe.stdin(b"x"), b"x");
}

#[test]
fn the_display_shows_deltas_tools_the_answer_and_a_sign_in_failure() {
    let delta = r#"{"event":"step_update","step_update":{"conversation_id":"6aa84135-411e-4380-8301-636d6c27badb","step_index":3,"state":"ACTIVE","step_type":"agent_response","text_delta":"banana"}}"#;
    assert_eq!(Agent::Agy.read(delta), [Event::Delta("banana".into())]);
    let failed = r#"{"event":"step_update","step_update":{"conversation_id":"6aa8","step_index":7,"state":"ERROR","step_type":"tool","tool_name":"write_file","tool_info":{"name":"write_file","parameters":{"Path":"probe.txt"},"error":{"type":"TOOL_ERROR","message":"Permission denied for write_file(probe.txt). Matches user-configured deny rule."}}}}"#;
    let Event::Observed(entry) = &Agent::Agy.read(failed)[0] else {
        panic!("an entry")
    };
    assert_eq!(entry["status"], "ERROR");
    let done = r#"{"event":"result","result":{"conversation_id":"6aa8","status":"SUCCESS","response":"banana\n","num_turns":1}}"#;
    assert_eq!(Agent::Agy.read(done), [Event::Answer("banana\n".into())]);
    let out = r#"{"event":"result","result":{"conversation_id":"","status":"ERROR","response":"","error":"authentication failed or timed out","finished_reason":"error"}}"#;
    let [Event::SignIn(said)] = &Agent::Agy.read(out)[..] else {
        panic!("a sign-in failure")
    };
    assert!(said.starts_with("Antigravity is not signed in"));
}
