//! Deterministic, regex-free secret scrubber for `report_feedback` text, which
//! leaves this machine for the host's operator. Recording never uses it: a
//! turn is kept exactly as the client sent it.

mod patterns;
#[cfg(test)]
mod tests;
mod tokens;

use std::borrow::Cow;

use patterns::{match_bearer, match_env_line, match_pem, match_uri, word_boundary_before};
use tokens::{match_jwt, match_prefix_token};

fn match_inline(bytes: &[u8], i: usize, rest: &str) -> Option<(usize, Cow<'static, str>)> {
    let b = bytes[i];
    if matches!(b, b'A' | b'a')
        && word_boundary_before(bytes, i)
        && let Some((n, r)) = match_bearer(rest)
    {
        return Some((n, r.into()));
    }
    if b.is_ascii_alphabetic()
        && (i == 0
            || !(bytes[i - 1].is_ascii_alphanumeric()
                || matches!(bytes[i - 1], b'_' | b'+' | b'.' | b'-')))
        && let Some((n, r)) = match_uri(rest)
    {
        return Some((n, r.into()));
    }
    if word_boundary_before(bytes, i) {
        if b == b'e'
            && let Some((n, r)) = match_jwt(rest)
        {
            return Some((n, r.into()));
        }
        if let Some((n, r)) = match_prefix_token(rest) {
            return Some((n, r.into()));
        }
    }
    None
}

/// Scrub high-confidence secrets from `input`, returning `(scrubbed, count)`.
pub fn scrub_text(input: &str) -> (String, usize) {
    let bytes = input.as_bytes();
    let mut out = String::new();
    let mut last = 0usize;
    let mut i = 0usize;
    let mut count = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if b >= 0x80 {
            i += 1;
            continue;
        }
        let rest = &input[i..];
        let matched: Option<(usize, Cow<'static, str>)> = if b == b'-' {
            match_pem(rest).map(|(n, r)| (n, r.into()))
        } else if i == 0 || bytes[i - 1] == b'\n' {
            match_env_line(rest)
                .map(|(n, r)| (n, r.into()))
                .or_else(|| match_inline(bytes, i, rest))
        } else {
            match_inline(bytes, i, rest)
        };
        if let Some((consumed, replacement)) = matched {
            if out.is_empty() {
                out.reserve(input.len());
            }
            out.push_str(&input[last..i]);
            out.push_str(&replacement);
            i += consumed;
            last = i;
            count += 1;
        } else {
            i += 1;
        }
    }

    if count == 0 {
        (input.to_string(), 0)
    } else {
        out.push_str(&input[last..]);
        (out, count)
    }
}
