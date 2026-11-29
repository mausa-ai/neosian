//! The plain-text sign-in answers of Cursor, Antigravity, Vibe and Muse
//! Code (X5b, X6a, X6b), as captured or read from each client.

use super::super::adapter::Agent;
use super::tests::unknown;
use super::*;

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

#[test]
fn muse_is_signed_in_by_its_usage_summary_and_out_by_its_own_words() {
    assert_eq!(typed(Agent::Muse), "muse usage --json");
    let usage = r#"{"schemaVersion":1,"allowance":null,"reason":"no_allowance","hint":null}"#;
    assert_eq!(classify(Agent::Muse, Some(0), usage, ""), Status::SignedIn);
    let out = "muse usage: not logged in: run `muse login` first\n";
    assert_eq!(classify(Agent::Muse, Some(1), "", out), Status::SignedOut);
    unknown(classify(
        Agent::Muse,
        Some(1),
        "",
        "muse usage: network error",
    ));
    let turn = "missing meta credentials: run `muse login` or set META_API_KEY, or save credentials at /x/muse/auth.json";
    assert!(stderr_said(Agent::Muse, 1, turn) && !stderr_said(Agent::Muse, 0, turn));
    assert!(instruction(Agent::Muse).contains("muse login"));
}
