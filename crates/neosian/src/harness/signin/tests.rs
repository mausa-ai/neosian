//! Sign-in status answers and in-turn sign-in failures (X4c). The answers
//! are the clients' own, read from their code without running them:
//! Claude Code 2.1.332's `auth status` (JSON from `{loggedIn, authMethod,
//! apiProvider, ...}`, `process.exit(loggedIn ? 0 : 1)`; the signed-in
//! shape also as captured in record/experiments/cache-hourly-2026-10-30/
//! raw/auth-summary.json), codex-cli 0.172.0's `login status` lines on
//! stderr, and OpenCode 2.3.2's `provider.auth` error type.

use serde_json::{Map, Value};

use super::super::adapter::Agent;
use super::*;

const CLAUDE_IN: &str = r#"{
  "loggedIn": true,
  "authMethod": "claude.ai",
  "apiProvider": "firstParty",
  "email": "person@example.com",
  "orgId": "0a1b2c3d-4e5f-6789-abcd-ef0123456789",
  "subscriptionType": "max"
}"#;

const CLAUDE_OUT: &str = r#"{
  "loggedIn": false,
  "authMethod": "none",
  "apiProvider": "firstParty",
  "analyticsDisabled": false,
  "loginExpiresAt": null
}"#;

fn unknown(status: Status) -> String {
    match status {
        Status::Unknown(reason) => reason,
        other => panic!("not unknown: {other:?}"),
    }
}

#[test]
fn each_client_has_its_own_status_command_or_none() {
    assert_eq!(typed(Agent::ClaudeCode), "claude auth status");
    assert_eq!(typed(Agent::Codex), "codex login status");
    assert_eq!(command(Agent::OpenCode), None);
}

#[test]
fn claude_code_is_signed_out_only_when_its_answer_says_so() {
    let claude =
        |code, stdout: &str, stderr: &str| classify(Agent::ClaudeCode, code, stdout, stderr);
    assert_eq!(claude(Some(0), CLAUDE_IN, ""), Status::SignedIn);
    assert_eq!(claude(Some(1), CLAUDE_OUT, ""), Status::SignedOut);
    // A contradiction or anything else is unknown, never signed out.
    assert!(matches!(
        claude(Some(0), CLAUDE_OUT, ""),
        Status::Unknown(_)
    ));
    assert!(matches!(claude(Some(1), CLAUDE_IN, ""), Status::Unknown(_)));
    let malformed = unknown(claude(Some(1), "{\"loggedIn\": fal", ""));
    assert!(malformed.contains("exit status 1"), "{malformed}");
    let older = unknown(claude(Some(1), "", "error: unknown command 'auth'\n"));
    assert!(
        !older.contains("unknown command"),
        "nothing printed is shown: {older}"
    );
    let killed = unknown(claude(None, "", ""));
    assert!(killed.starts_with("exit status a signal"), "{killed}");
    // Only the expected exit code says signed out (X4f Q9).
    assert!(matches!(
        claude(Some(2), CLAUDE_OUT, ""),
        Status::Unknown(_)
    ));
}

#[test]
fn codex_is_signed_out_only_when_it_says_not_logged_in() {
    let codex = |code, stderr: &str| classify(Agent::Codex, code, "", stderr);
    assert_eq!(
        codex(Some(0), "Logged in using ChatGPT\n"),
        Status::SignedIn
    );
    assert_eq!(
        codex(Some(0), "Logged in using access token\n"),
        Status::SignedIn
    );
    assert_eq!(
        codex(Some(0), "API key configured - sk-proj-***ABCDE\n"),
        Status::SignedIn
    );
    assert_eq!(codex(Some(1), "Not logged in\n"), Status::SignedOut);
    assert!(matches!(
        codex(Some(0), "Not logged in\n"),
        Status::Unknown(_)
    ));
    // Codex itself cannot tell for some providers: unknown, so it starts.
    let deferred = codex(
        Some(0),
        "Authentication is checked when you send a request.\n",
    );
    assert!(matches!(deferred, Status::Unknown(_)));
    let network = unknown(codex(
        Some(1),
        "Error checking login status: error sending request for url (https://auth.openai.com/oauth/token)\n",
    ));
    assert!(!network.contains("Error checking"), "{network}");
    assert!(!network.contains("auth.openai.com"), "{network}");
    // Signed out only when the answer says that and nothing else (X4f Q9).
    let both = codex(Some(1), "Not logged in\nLogged in using ChatGPT\n");
    assert!(matches!(both, Status::Unknown(_)));
    assert!(matches!(
        codex(Some(2), "Not logged in\n"),
        Status::Unknown(_)
    ));
}

#[test]
fn an_unknown_answer_shows_no_credential_or_personal_detail() {
    let said = "Error checking login status: token sk-proj-abc123SECRET456 in /Users/someone/.codex/auth.json for person@example.com key=v4lue ********ABCDE\nsecond line s3cret";
    let shown = unknown(classify(Agent::Codex, Some(1), "", said));
    for secret in [
        "abc123SECRET456",
        "someone",
        "person@",
        "v4lue",
        "ABCDE",
        "s3cret",
    ] {
        assert!(!shown.contains(secret), "{secret} in {shown}");
    }
    assert!(!shown.contains("token"), "no word of the answer: {shown}");
    let short = unknown(classify(Agent::Codex, Some(1), "", "bearer abcdefghij\n"));
    assert!(!short.contains("abcdefghij"), "{short}");
    assert!(!scrub("\u{1b}[31mred\u{1b}[0m ok").contains('\u{1b}'));
    assert!(scrub(&"word ".repeat(100)).len() <= 160);
    let json = unknown(classify(Agent::ClaudeCode, Some(2), CLAUDE_IN, ""));
    assert!(!json.contains("person@example.com"), "{json}");
}

fn object(line: &str) -> Map<String, Value> {
    match serde_json::from_str(line).unwrap() {
        Value::Object(map) => map,
        _ => panic!("not an object"),
    }
}

#[test]
fn a_sign_in_failure_in_a_turn_is_the_same_instruction() {
    let instruction = |agent| Event::SignIn(super::instruction(agent));
    let assistant = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Login expired · Please run /login"}]},"parent_tool_use_id":null,"error":"authentication_failed"}"#;
    let read = super::super::claude::read(&object(assistant));
    assert_eq!(read[0], instruction(Agent::ClaudeCode));
    for result in [
        "Not logged in · Please run /login",
        "Authentication required · Sign in again to continue",
    ] {
        let line = serde_json::json!({"type": "result", "subtype": "success", "is_error": true, "result": result});
        let read = super::super::claude::read(line.as_object().unwrap());
        assert_eq!(read, [instruction(Agent::ClaudeCode)], "{result}");
    }
    let key = r#"{"type":"result","subtype":"success","is_error":true,"result":"Invalid API key · Fix external API key"}"#;
    assert!(matches!(
        super::super::claude::read(&object(key))[..],
        [Event::Failure(_)]
    ));

    let refresh = r#"{"type":"turn.failed","error":{"message":"Your access token could not be refreshed. Please log out and sign in again."}}"#;
    assert_eq!(
        super::super::codex::read(&object(refresh)),
        [instruction(Agent::Codex)]
    );
    let quota = r#"{"type":"turn.failed","error":{"message":"quota exceeded"}}"#;
    assert!(matches!(
        super::super::codex::read(&object(quota))[..],
        [Event::Failure(_)]
    ));

    let auth = r#"{"type":"error","sessionID":"ses_1","error":{"type":"provider.auth","message":"invalid x-api-key"}}"#;
    let read = super::super::opencode::read(&object(auth));
    assert_eq!(read[1], instruction(Agent::OpenCode));
    for agent in Agent::ALL {
        let sentence = super::instruction(agent);
        assert!(sentence.contains("outside the child"), "{sentence}");
        assert!(!sentence.contains('\u{2014}'));
    }
    assert!(super::instruction(Agent::Codex).contains("codex login"));
    assert!(super::instruction(Agent::ClaudeCode).contains("claude auth login"));
    assert!(super::instruction(Agent::OpenCode).contains("opencode auth login"));
}

/// Pi 1.7.0's stderr without a key, as captured with no provider
/// (record/investigation-2026-11-28/streams/pi-no-model.stderr.txt).
const PI_NO_KEY_STDERR: &str =
    "Warning: No models available. Use /login to log into a provider via OAuth or API key. See:
  ~/.pi/agent/install/releases/1.7.0/node_modules/@earendil-works/pi-coding-agent/docs/providers.md
No API key found for the selected model.

Use /login to log into a provider via OAuth or API key. See:
";

#[test]
fn pi_is_signed_out_only_on_its_captured_answer() {
    assert_eq!(typed(Agent::Pi), "pi auth check --json");
    // Captured signed out; the ready and invalid shapes are its help's.
    let out =
        r#"{"status":"not_ready","provider":"anthropic","reason":"credentials_not_configured"}"#;
    assert_eq!(classify(Agent::Pi, Some(1), out, ""), Status::SignedOut);
    let ready = r#"{"status":"ready","provider":"anthropic"}"#;
    assert_eq!(classify(Agent::Pi, Some(0), ready, ""), Status::SignedIn);
    let invalid = r#"{"status":"invalid","provider":"nobody"}"#;
    assert_eq!(classify(Agent::Pi, Some(2), invalid, ""), Status::Invalid);
    let expired = r#"{"status":"not_ready","reason":"expired"}"#;
    for (code, said) in [
        (Some(1), "not_ready"),
        (Some(1), expired),
        (Some(0), out),
        (Some(2), ready),
        (None, out),
    ] {
        assert!(!unknown(classify(Agent::Pi, code, said, "")).contains("anthropic"));
    }
    assert!(stderr_said(Agent::Pi, 1, PI_NO_KEY_STDERR));
    assert!(!stderr_said(Agent::Pi, 0, PI_NO_KEY_STDERR));
    assert!(!stderr_said(Agent::ClaudeCode, 1, PI_NO_KEY_STDERR));
    assert!(!stderr_said(Agent::Pi, 1, "Warning: No models available."));
    assert!(instruction(Agent::Pi).contains("pi auth login"));
}

#[test]
fn cursor_is_signed_in_only_by_a_listing_and_out_only_by_its_auth_failures() {
    assert_eq!(typed(Agent::Cursor), "cursor-agent models");
    let listing =
        "Available models\n\nauto - Auto (current)\ngpt-5 - GPT-5\n\nTip: use --model <id>";
    assert_eq!(
        classify(Agent::Cursor, Some(0), listing, ""),
        Status::SignedIn
    );
    // Captured on this machine's stale sign-in, which `status` calls signed in.
    let missing = "Error: Authentication required. Run 'agent login', pass --api-key/--auth-token, or set CURSOR_API_KEY/CURSOR_AUTH_TOKEN.\n";
    assert_eq!(
        classify(Agent::Cursor, Some(1), "", missing),
        Status::SignedOut
    );
    let expired = "Authentication failed: your Cursor credentials or API key are invalid or expired.\nIf you set CURSOR_API_KEY, check that it is correct, or run `cursor-agent login` to re-authenticate.\n";
    assert_eq!(
        classify(Agent::Cursor, Some(1), "", expired),
        Status::SignedOut
    );
    for (code, out, err) in [
        (
            Some(1),
            "",
            "Failed to load models: getaddrinfo ENOTFOUND api2.cursor.sh",
        ),
        (Some(0), "No models available for this account.", ""),
        (Some(0), "✓ Logged in", ""),
        (Some(1), "Available models", missing),
        (None, "", missing),
    ] {
        unknown(classify(Agent::Cursor, code, out, err));
    }
    let turn = "Error: Authentication required. Please run 'agent login' first, or set CURSOR_API_KEY environment variable.";
    assert!(stderr_said(Agent::Cursor, 1, turn));
    assert!(!stderr_said(Agent::Cursor, 0, turn));
    assert!(!stderr_said(Agent::Pi, 1, turn));
    assert!(!stderr_said(
        Agent::Cursor,
        1,
        "Error: Authentication required."
    ));
    assert!(instruction(Agent::Cursor).contains("cursor-agent login"));
}

#[test]
fn antigravity_is_signed_in_by_its_listing_and_vibe_by_its_turn() {
    assert_eq!(typed(Agent::Agy), "agy models");
    let listing = "gemini-3.8-flash-low\tGemini 3.8 Flash (Low)\nclaude-sonnet-4-6\tClaude Sonnet 4.6 (Thinking)\n";
    let fetching = "Fetching available models...\n";
    assert_eq!(
        classify(Agent::Agy, Some(0), listing, fetching),
        Status::SignedIn
    );
    let out = "Fetching available models...\nError: Please sign in to view available models. Launch the CLI without arguments to sign in.\n";
    assert_eq!(classify(Agent::Agy, Some(1), "", out), Status::SignedOut);
    unknown(classify(
        Agent::Agy,
        Some(1),
        "",
        "Error: network unreachable",
    ));
    unknown(classify(Agent::Agy, Some(0), "", fetching));
    assert!(command(Agent::Vibe).is_none());
    let missing = "Reading API keys from the macOS Keychain (set them as environment variables to skip this)\nError: Missing MISTRAL_API_KEY environment variable for mistral provider\n";
    assert!(stderr_said(Agent::Vibe, 1, missing));
    assert!(!stderr_said(Agent::Vibe, 0, missing));
    assert!(!stderr_said(
        Agent::Vibe,
        1,
        "Error: Unknown model: x. Available: y"
    ));
    assert!(instruction(Agent::Vibe).contains("vibe --setup"));
}
