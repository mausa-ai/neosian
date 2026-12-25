//! Unit tests for `report_feedback`: gating, scrubbing, HTTP status handling,
//! read-only withholding, origin validation, and profile selection wiring.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use serde_json::{Map, Value, json};

use super::{NAME, from_selection, say, validate_origin, validate_url};
use crate::login::local::{self, State};
use crate::mcp::rpc::{Answer, Handler};
use crate::mcp::server::Server;
use crate::memory::dispatch::Memory;
use crate::memory::mounts::Mount;
use crate::profile::files::{Binding, Endpoint};
use crate::profile::resolve::Resolved;
use crate::remote::selection::Selection;
use crate::state::records::HistoryReader;
use crate::store::grammar::Actor;
use crate::testing::Scratch;

fn local_server(scratch: &Scratch) -> Server {
    let history = HistoryReader::open(&Selection::File(scratch.path().to_path_buf())).unwrap();
    let mounts = vec![Mount::new("user:me", "memories", (false, false), "").unwrap()];
    let memory = Memory {
        store: history.state(),
        mounts,
        actor: Actor::parse("mcp:claude-code").unwrap(),
    };
    Server::new(memory, history, String::new())
}

fn call_rpc(server: &mut Server, method: &str, params: Option<Value>) -> Value {
    let map = params.map(|v| v.as_object().unwrap().clone());
    match server.handle(method, map.as_ref()) {
        Answer::Result(value) => value,
        Answer::Error { code, message, .. } => panic!("unexpected RPC error {code}: {message}"),
    }
}

fn call_feedback(server: &mut Server, args: Value) -> (bool, String) {
    let answer = call_rpc(
        server,
        "tools/call",
        Some(json!({"name": NAME, "arguments": args})),
    );
    (
        answer["isError"].as_bool().unwrap(),
        answer["content"][0]["text"].as_str().unwrap().to_string(),
    )
}

fn tool_names(server: &mut Server) -> Vec<String> {
    call_rpc(server, "tools/list", None)["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect()
}

type Captured = (String, Map<String, Value>, Value);

fn one_shot_http(
    status: &'static str,
    reply_body: &'static str,
) -> (String, thread::JoinHandle<Captured>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let (mut buf, mut chunk, mut header_end, mut content_len) =
            (Vec::new(), [0u8; 4096], None, 0usize);
        loop {
            let n = stream.read(&mut chunk).unwrap();
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
            if header_end.is_none()
                && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
            {
                header_end = Some(pos + 4);
                for line in String::from_utf8_lossy(&buf[..pos]).lines().skip(1) {
                    if let Some((k, v)) = line.split_once(':')
                        && k.eq_ignore_ascii_case("content-length")
                    {
                        content_len = v.trim().parse().unwrap_or(0);
                    }
                }
            }
            if let Some(start) = header_end
                && buf.len() >= start + content_len
            {
                break;
            }
        }
        let start = header_end.unwrap();
        let head = String::from_utf8_lossy(&buf[..start - 4]);
        let mut lines = head.lines();
        let req_line = lines.next().unwrap_or_default().to_string();
        let mut headers = Map::new();
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                headers.insert(k.trim().to_ascii_lowercase(), json!(v.trim()));
            }
        }
        let parsed: Value = serde_json::from_slice(&buf[start..start + content_len]).unwrap();
        let resp = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply_body}",
            reply_body.len()
        );
        stream.write_all(resp.as_bytes()).unwrap();
        (req_line, headers, parsed)
    });
    (format!("http://{addr}/api/v1/feedback"), handle)
}

#[test]
fn local_server_does_not_expose_or_allow_report_feedback() {
    let scratch = Scratch::new("fb-local");
    let mut server = local_server(&scratch);
    assert!(!tool_names(&mut server).contains(&NAME.to_string()));
    let (is_error, text) = call_feedback(
        &mut server,
        json!({"kind": "bug", "summary": "something broke in memory"}),
    );
    assert!(is_error);
    assert_eq!(text, "Tool 'report_feedback' not found");
}

#[test]
fn read_only_server_withholds_report_feedback() {
    let scratch = Scratch::new("fb-ro");
    let mut server = local_server(&scratch)
        .with_feedback("http://127.0.0.1:9/api/v1/feedback", "tok", "claude-code")
        .read_only();
    assert!(!tool_names(&mut server).contains(&NAME.to_string()));
    let (is_error, text) = call_feedback(
        &mut server,
        json!({"kind": "bug", "summary": "something broke in memory"}),
    );
    assert!(is_error);
    assert_eq!(
        text,
        "Tool 'report_feedback' is refused: this neosian server is read-only"
    );
}

#[test]
fn submits_scrubbed_payload_and_handles_statuses_cleanly() {
    let scratch = Scratch::new("fb-submit");
    let (url, handle) = one_shot_http("201 Created", r#"{"id":"fb-42"}"#);
    let mut server = local_server(&scratch).with_feedback(&url, "secret-bearer-xyz", "claude-code");
    let listed = call_rpc(&mut server, "tools/list", None);
    let tool = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == NAME)
        .expect("report_feedback is listed");
    assert_eq!(tool["annotations"]["readOnlyHint"], json!(false));
    assert_eq!(tool["annotations"]["destructiveHint"], json!(false));

    let raw_key = "sk-ant-api03-1234567890abcdef1234567890";
    let raw_gh = "ghp_1234567890abcdefghij1234567890abcd";
    let (is_error, text) = call_feedback(
        &mut server,
        json!({
            "kind": "bug",
            "summary": format!("Failed calling search with {raw_key} and Authorization: Bearer {raw_gh}"),
            "tool": "search_memory",
            "error_code": "memory_conflict"
        }),
    );
    assert!(!is_error, "{text}");
    assert_eq!(text, "Feedback submitted (id: fb-42). Thank you.");

    let (req_line, headers, body) = handle.join().unwrap();
    assert!(req_line.starts_with("POST /api/v1/feedback "));
    assert_eq!(
        headers.get("authorization").and_then(Value::as_str),
        Some("Bearer secret-bearer-xyz")
    );
    assert_eq!(body["kind"], json!("bug"));
    assert_eq!(body["tool"], json!("search_memory"));
    assert_eq!(body["error_code"], json!("memory_conflict"));
    assert_eq!(body["client"], json!("claude-code"));
    assert_eq!(body["neosian_version"], json!(crate::version::VERSION));
    assert_eq!(
        body["platform"],
        json!(format!(
            "{}/{}",
            std::env::consts::OS,
            std::env::consts::ARCH
        ))
    );
    let sent_summary = body["summary"].as_str().unwrap();
    assert!(!sent_summary.contains(raw_key) && !sent_summary.contains(raw_gh));
    assert!(sent_summary.contains("[REDACTED:anthropic_key]"));
    assert!(sent_summary.contains("[REDACTED:bearer_token]"));

    let (url201, h201) = one_shot_http("201 Created", "{}");
    let mut s201 = local_server(&scratch).with_feedback(&url201, "tok", "codex");
    let (err201, txt201) = call_feedback(
        &mut s201,
        json!({"kind": "feature", "summary": "Allow filtering by workspace in search"}),
    );
    h201.join().unwrap();
    assert!(!err201 && txt201 == say("submitted_no_id", &[]));

    let (url429, h429) = one_shot_http("429 Too Many Requests", r#"{"error":"slow_down"}"#);
    let mut s429 = local_server(&scratch).with_feedback(&url429, "tok", "codex");
    let (err429, txt429) = call_feedback(
        &mut s429,
        json!({"kind": "friction", "summary": "Search response took longer than expected"}),
    );
    h429.join().unwrap();
    assert!(err429 && txt429 == say("rate_limited", &[]));

    let (url500, h500) = one_shot_http("500 Internal Server Error", "secret stack trace");
    let mut s500 = local_server(&scratch).with_feedback(&url500, "tok", "codex");
    let (err500, txt500) = call_feedback(
        &mut s500,
        json!({"kind": "bug", "summary": "Server returned an unexpected error"}),
    );
    h500.join().unwrap();
    assert!(err500 && txt500.contains("HTTP 500") && !txt500.contains("stack trace"));

    let (short_err, short_txt) = call_feedback(
        &mut s429,
        json!({"kind": "feature", "summary": "too short"}),
    );
    assert!(short_err && short_txt.contains("between 10 and 2000"));
    let (tool_err, _) = call_feedback(
        &mut s429,
        json!({"kind": "bug", "summary": "valid summary text here", "tool": "x".repeat(65)}),
    );
    assert!(tool_err);
}

#[test]
fn origin_validation_rejects_cross_origin_and_unsafe_urls() {
    validate_origin(
        "https://cloud.neosian.com/api/v1/machine/host",
        "https://CLOUD.NEOSIAN.COM:443/api/v1/feedback",
    )
    .unwrap();
    validate_origin("http://127.0.0.1:8080/host", "http://127.0.0.1:8080/fb").unwrap();
    validate_origin("http://localhost:8080/host", "http://localhost:8080/fb").unwrap();
    for bad in [
        "https://evil.example/api/v1/feedback",
        "https://cloud.neosian.com:8443/api/v1/feedback",
        "http://cloud.neosian.com/api/v1/feedback",
        "https://user:pass@cloud.neosian.com/api/v1/feedback",
        "https://cloud.neosian.com/api/v1/feedback?q=1",
        "https://cloud.neosian.com/api/v1/feedback#x",
    ] {
        assert!(
            validate_origin("https://cloud.neosian.com/api/v1/machine/host", bad).is_err(),
            "must reject {bad}"
        );
    }
    assert!(validate_url("http://example.com/feedback").is_err());
    assert!(validate_url("http://127.0.0.1.evil.com/feedback").is_err());
}

#[test]
fn selection_wires_feedback_only_for_unpinned_logged_in_remote_profiles() {
    let scratch = Scratch::new("fb-selection");
    let actor = Actor::parse("mcp:claude-code").unwrap();
    assert!(from_selection(&Selection::File(scratch.path().into()), &actor, false).is_none());

    let token = "valid-machine-token-1234567890";
    let digest = local::digest(token.as_bytes());
    let profile = crate::profile::parse(
        "profile_format = 1\nworkspace_id = '11111111-1111-4111-8111-111111111111'\nname = 'Personal'\nsources = ['cloud']\n\
         [[mounts]]\nsource = 'cloud'\nscope = 'user:me'\npath = 'me'\naccess = 'rw'\n",
    )
    .unwrap();
    crate::profile::files::write(scratch.path(), "personal", &profile, true).unwrap();
    let state_toml = format!(
        "login_format = 1\nhost = 'https://cloud.neosian.com/api/v1/machine/host'\n\
         state_url = 'https://cloud.neosian.com/state'\ndefault_profile = 'personal'\n\
         managed = ['personal']\nprojects = []\ncapture = false\nnotice = ''\n\
         refreshed_at = '2026-12-23T00:00:00Z'\nrefresh_after_seconds = 3600\n\
         credential_source = 'file'\ncredential_digest = '{digest}'\nsigned_out = false\n\
         [installed]\n[account]\nid = 'acct-1'\nemail = 'u@neosian.test'\n\
         [discovery]\nhost_format = 1\nname = 'neosian cloud'\n\
         device_authorization_endpoint = 'https://cloud.neosian.com/device'\n\
         token_endpoint = 'https://cloud.neosian.com/token'\n\
         machine_endpoint = 'https://cloud.neosian.com/machine'\n\
         revocation_endpoint = 'https://cloud.neosian.com/logout'\n\
         feedback_endpoint = 'https://cloud.neosian.com/api/v1/feedback'\n\
         scopes = ['state:read']\n"
    );
    let state: State = toml::from_str(&state_toml).unwrap();
    local::write(scratch.path(), local::STATE, &state).unwrap();
    let cred: crate::login::device::Credential = serde_json::from_value(json!({
        "credential_format": 1,
        "host": "https://cloud.neosian.com/api/v1/machine/host",
        "revocation_endpoint": "https://cloud.neosian.com/logout",
        "account_id": "acct-1",
        "token": token,
        "token_id": "tok-1",
        "name": "test",
    }))
    .unwrap();
    // Windows keeps the credential under DPAPI, so a plain write is unreadable there.
    local::write_secret(scratch.path(), local::CREDENTIAL, &cred).unwrap();
    let mut bindings = BTreeMap::new();
    bindings.insert(
        "cloud".into(),
        Binding {
            endpoint: Endpoint::Http {
                url: "https://cloud.neosian.com/state".into(),
                token_env: local::TOKEN_ENV.into(),
            },
            capture: Default::default(),
        },
    );
    let resolved = Resolved {
        name: "personal".into(),
        profile,
        bindings,
        installation_id: "00000000-0000-0000-0000-000000000001".into(),
        home: scratch.path().to_path_buf(),
        project: scratch.path().to_path_buf(),
        login: Some(state),
    };
    let selected = Selection::Profile(Box::new(resolved));
    assert!(from_selection(&selected, &actor, false).is_some());
    assert!(from_selection(&selected, &actor, true).is_none());
}
