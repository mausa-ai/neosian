//! The literal binary, as a shell or an installer meets it.

mod support;

use support::Scratch;

fn neosian(args: &[&str]) -> std::process::Output {
    let scratch = Scratch::new("bin-cli");
    support::binary(scratch.path())
        .args(args)
        .output()
        .expect("the binary runs")
}

#[test]
fn version_is_one_greppable_line() {
    let output = neosian(&["version"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("neosian v{}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn docs_lists_then_prints_a_page() {
    let listing = neosian(&["docs"]);
    assert!(listing.status.success());
    let stdout = String::from_utf8(listing.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 19);
    assert!(stdout.lines().any(|line| line.starts_with("login ")));
    assert!(stdout.lines().any(|line| line.starts_with("harness ")));
    assert!(
        stdout
            .lines()
            .any(|line| line.starts_with("native-memory "))
    );
    assert!(stdout.lines().any(|line| line.starts_with("exchange ")));
    assert!(stdout.lines().any(|line| line.starts_with("changes ")));
    assert!(stdout.lines().any(|line| line.starts_with("governance ")));
    assert!(stdout.lines().any(|line| line.starts_with("knowledge ")));
    assert!(stdout.lines().any(|line| line.starts_with("profiles ")));
    assert!(stdout.starts_with("quickstart  "));
    assert_eq!(
        String::from_utf8(listing.stderr).unwrap(),
        "hint: neosian docs <topic> prints a page\n"
    );
    let page = neosian(&["docs", "cli"]);
    assert!(page.status.success());
    let body = String::from_utf8(page.stdout).unwrap();
    assert!(body.starts_with('#') && body.ends_with('\n'));
}

#[test]
fn a_bad_invocation_exits_two() {
    assert_eq!(neosian(&["docs", "nope"]).status.code(), Some(2));
    assert_eq!(neosian(&["nope"]).status.code(), Some(2));
}

#[test]
fn the_container_probe_needs_no_token_or_store() {
    // A reserved but unserved port refuses promptly. The deliberately bad
    // DSN and absent token would fail server construction before any request.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    drop(listener);
    let scratch = Scratch::new("bin-healthcheck");
    let output = support::binary(scratch.path())
        .args(["serve", "--healthcheck", "--port", &port])
        .env_remove("NEOSIAN_SERVE_TOKEN")
        .env("NEOSIAN_POSTGRES_DSN", "not-a-dsn")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .starts_with("healthcheck:")
    );
    assert_eq!(
        neosian(&["serve", "--healthcheck", "--port", "0"])
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn help_is_clean_and_lists_doctor() {
    let output = neosian(&["--help"]);
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains("doctor"), "{help}");
    assert!(help.contains("Quick start:"), "{help}");
    assert!(!help.contains("DESIGN §"), "{help}");
    assert!(!help.contains("(§"), "{help}");
}

#[test]
fn doctor_json_and_bundle_run_cleanly_offline() {
    let scratch = Scratch::new("bin-doctor");
    let json_out = support::binary(scratch.path())
        .args(["doctor", "--offline", "--json"])
        .output()
        .unwrap();
    assert!(json_out.status.success());
    let parsed: serde_json::Value = serde_json::from_slice(&json_out.stdout).unwrap();
    assert_eq!(parsed["ok"], true);
    let names: Vec<&str> = parsed["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "binary",
            "login",
            "endpoint",
            "workspace",
            "agents",
            "spool"
        ]
    );

    let bundle_out = support::binary(scratch.path())
        .args(["doctor", "--offline", "--bundle"])
        .output()
        .unwrap();
    assert!(bundle_out.status.success());
    let bundle = String::from_utf8(bundle_out.stdout).unwrap();
    assert!(bundle.contains("--- neosian doctor bundle (content-free) ---"));
    assert!(bundle.contains("--- end bundle ---"));
}

#[test]
fn record_scrubs_secrets_before_spooling_and_storing() {
    use std::io::Write;
    use std::process::Stdio;

    let scratch = Scratch::new("bin-scrub");
    let home = scratch.path().join(".isolated-neosian");
    let payloads = [
        r#"{"session_id":"scrub-e2e","hook_event_name":"UserPromptSubmit","prompt":"Use sk-ant-api03-secretvalue1234567890abcd and postgres://admin:s3cr3tpass@db.local/app"}"#,
        r#"{"session_id":"scrub-e2e","hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"cmd":"cat .env"},"tool_response":"OPENAI_API_KEY=plainsecretvalue9999\n"}"#,
        r#"{"session_id":"scrub-e2e","hook_event_name":"Stop","last_assistant_message":"done"}"#,
    ];
    for (idx, body) in payloads.iter().enumerate() {
        let mut child = support::binary(scratch.path())
            .args(["record", "--scope", "user:scrub", "--json"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(body.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "step {idx}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        if idx < 2 {
            // Check raw spool file before Stop lands it.
            let spool = std::fs::read_to_string(home.join("spool/scrub-e2e.jsonl")).unwrap();
            assert!(!spool.contains("secretvalue1234567890abcd"), "{spool}");
            assert!(!spool.contains("s3cr3tpass"), "{spool}");
            assert!(!spool.contains("plainsecretvalue9999"), "{spool}");
        }
    }
    let stored = std::fs::read_to_string(home.join("conversations/scrub-e2e/turns.jsonl")).unwrap();
    assert!(!stored.contains("secretvalue1234567890abcd"), "{stored}");
    assert!(!stored.contains("s3cr3tpass"), "{stored}");
    assert!(!stored.contains("plainsecretvalue9999"), "{stored}");
    assert!(stored.contains("[REDACTED:anthropic_key]"), "{stored}");
    assert!(
        stored.contains("postgres://admin:[REDACTED:password]@db.local/app"),
        "{stored}"
    );
    assert!(
        stored.contains("OPENAI_API_KEY=[REDACTED:env_secret]"),
        "{stored}"
    );
}
