//! Known token prefix and JWT matchers for the client-side secret scrubber.

use super::patterns::{is_word_char, scan_while};

fn is_tok_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn is_slack_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-'
}

type PrefixRule = (&'static str, fn(u8) -> bool, &'static str);

const PREFIX_RULES: &[PrefixRule] = &[
    ("sk-ant-", is_tok_char, "[REDACTED:anthropic_key]"),
    ("sk-proj-", is_tok_char, "[REDACTED:api_key]"),
    ("sk-live-", is_tok_char, "[REDACTED:api_key]"),
    ("sk_live_", is_tok_char, "[REDACTED:api_key]"),
    ("rk_live_", is_tok_char, "[REDACTED:api_key]"),
    ("sk_test_", is_tok_char, "[REDACTED:api_key]"),
    ("github_pat_", is_word_char, "[REDACTED:github_token]"),
    ("ghp_", is_word_char, "[REDACTED:github_token]"),
    ("gho_", is_word_char, "[REDACTED:github_token]"),
    ("ghu_", is_word_char, "[REDACTED:github_token]"),
    ("ghs_", is_word_char, "[REDACTED:github_token]"),
    ("ghr_", is_word_char, "[REDACTED:github_token]"),
    ("xoxb-", is_slack_char, "[REDACTED:slack_token]"),
    ("xoxp-", is_slack_char, "[REDACTED:slack_token]"),
    ("xoxa-", is_slack_char, "[REDACTED:slack_token]"),
    ("xoxr-", is_slack_char, "[REDACTED:slack_token]"),
    ("xoxs-", is_slack_char, "[REDACTED:slack_token]"),
];

/// Match JWTs: `eyJ[A-Za-z0-9_-]{8,}.eyJ[A-Za-z0-9_-]{8,}.[A-Za-z0-9_-]{8,}`.
pub(super) fn match_jwt(rest: &str) -> Option<(usize, &'static str)> {
    if !rest.starts_with("eyJ") {
        return None;
    }
    let bytes = rest.as_bytes();
    let s1 = scan_while(bytes, 3, is_tok_char);
    if s1 - 3 < 8 || bytes.get(s1) != Some(&b'.') || !rest[s1 + 1..].starts_with("eyJ") {
        return None;
    }
    let s2 = scan_while(bytes, s1 + 4, is_tok_char);
    if s2 - (s1 + 4) < 8 || bytes.get(s2) != Some(&b'.') {
        return None;
    }
    let s3 = scan_while(bytes, s2 + 1, is_tok_char);
    (s3 - (s2 + 1) >= 8).then_some((s3, "[REDACTED:jwt]"))
}

/// Match high-confidence known token prefixes.
pub(super) fn match_prefix_token(rest: &str) -> Option<(usize, &'static str)> {
    let bytes = rest.as_bytes();
    if rest.starts_with("AKIA") {
        let end = scan_while(bytes, 4, |b| b.is_ascii_uppercase() || b.is_ascii_digit());
        return (end == 20 && bytes.get(end).is_none_or(|b| !is_word_char(*b)))
            .then_some((20, "[REDACTED:aws_key]"));
    }
    if rest.starts_with("AIza") {
        let end = scan_while(bytes, 4, is_tok_char);
        return (end == 39).then_some((39, "[REDACTED:google_api_key]"));
    }
    for (prefix, kind) in [
        ("hf_", "[REDACTED:hf_token]"),
        ("npm_", "[REDACTED:npm_token]"),
    ] {
        if rest.starts_with(prefix) {
            let end = scan_while(bytes, prefix.len(), |b| b.is_ascii_alphanumeric());
            let ok = end - prefix.len() >= 20 && bytes.get(end).is_none_or(|b| !is_word_char(*b));
            return ok.then_some((end, kind));
        }
    }
    if rest.starts_with("tok_") {
        let end = scan_while(bytes, 4, is_tok_char);
        let lower = rest[..end].to_ascii_lowercase();
        let ok =
            end - 4 >= 16 && !lower.contains("not-a-secret") && !lower.contains("not_a_secret");
        return ok.then_some((end, "[REDACTED:api_token]"));
    }
    for &(prefix, charset, kind) in PREFIX_RULES {
        if rest.starts_with(prefix) {
            let end = scan_while(bytes, prefix.len(), charset);
            let ok = end >= 20 && !rest[..end].to_ascii_lowercase().contains("not-a-secret");
            return ok.then_some((end, kind));
        }
    }
    None
}
