//! Deterministic, regex-free client-side secret scrubber applied before
//! recorded hook spans hit the local spool or remote store.

mod patterns;
#[cfg(test)]
mod tests;
mod tokens;

use std::borrow::Cow;

use serde_json::Value;

use super::payload::Record;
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

/// Recursively scrub secrets from string values inside a JSON `Value`.
pub fn scrub_value(value: &mut Value) -> usize {
    match value {
        Value::String(text) => {
            let (scrubbed, count) = scrub_text(text);
            if count > 0 {
                *text = scrubbed;
            }
            count
        }
        Value::Array(items) => items.iter_mut().map(scrub_value).sum(),
        Value::Object(map) => map.values_mut().map(scrub_value).sum(),
        _ => 0,
    }
}

/// Scrub secret-bearing content fields of a reduced spool `Record` in place.
pub fn scrub_record(record: &mut Record) -> usize {
    let mut total = 0;
    for key in ["text", "input", "response"] {
        if let Some(value) = record.get_mut(key) {
            total += scrub_value(value);
        }
    }
    total
}
