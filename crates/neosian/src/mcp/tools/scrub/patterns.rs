//! PEM, `.env`, Bearer header and credentialed URI matchers for the scrubber.

const ENV_SUFFIXES: &[&str] = &[
    "_API_KEY",
    "_SECRET",
    "_SECRET_KEY",
    "_ACCESS_KEY",
    "_PRIVATE_KEY",
    "_TOKEN",
    "_PASSWORD",
    "_PASSWD",
];

const URI_SCHEMES: &[&str] = &[
    "postgresql://",
    "postgres://",
    "mariadb://",
    "mysql://",
    "rediss://",
    "redis://",
    "mongodb+srv://",
    "mongodb://",
    "amqps://",
    "amqp://",
    "https://",
    "http://",
];

pub(super) fn is_word_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

pub(super) fn word_boundary_before(bytes: &[u8], i: usize) -> bool {
    i == 0 || !is_word_char(bytes[i - 1])
}

pub(super) fn scan_while(bytes: &[u8], mut i: usize, pred: impl Fn(u8) -> bool) -> usize {
    while i < bytes.len() && pred(bytes[i]) {
        i += 1;
    }
    i
}

fn starts_ignore_case(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.len() >= needle.len() && haystack[..needle.len()].eq_ignore_ascii_case(needle)
}

fn is_placeholder(value: &str) -> bool {
    if value.starts_with("[REDACTED:")
        || matches!(value.as_bytes().first(), Some(b'<' | b'[' | b'$' | b'{'))
    {
        return true;
    }
    let lower = value.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "true"
            | "false"
            | "null"
            | "none"
            | "changeme"
            | "example"
            | "dummy"
            | "test"
            | "placeholder"
    ) || [
        "your_",
        "your-",
        "changeme",
        "example",
        "dummy",
        "test_",
        "test-",
        "placeholder",
        "replace_",
    ]
    .iter()
    .any(|p| lower.starts_with(p))
        || lower.contains("not-a-secret")
        || lower.contains("not_a_secret")
        || lower.contains("...")
        || lower.contains("***")
}

/// Match `-----BEGIN ... PRIVATE KEY-----` through `-----END ... PRIVATE KEY-----`.
pub(super) fn match_pem(rest: &str) -> Option<(usize, &'static str)> {
    if !rest.starts_with("-----BEGIN ") {
        return None;
    }
    let line_end = rest.find('\n').unwrap_or(rest.len());
    let header = rest[..line_end].trim_end_matches('\r');
    let label = header
        .strip_prefix("-----BEGIN ")?
        .strip_suffix("PRIVATE KEY-----")?;
    if label.len() > 64
        || !label
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b' ' || b == b'-')
    {
        return None;
    }
    let mut search = line_end;
    while let Some(rel) = rest[search..].find("-----END ") {
        let start = search + rel;
        let end_line = rest[start..].find('\n').map_or(rest.len(), |n| start + n);
        let footer = rest[start..end_line].trim_end_matches('\r');
        if let Some(after) = footer.strip_prefix("-----END ")
            && after.ends_with("PRIVATE KEY-----")
        {
            return Some((start + footer.len(), "[REDACTED:private_key]"));
        }
        search = start + 9;
    }
    None
}

/// Match `.env` / shell assignment lines at line start.
pub(super) fn match_env_line(rest: &str) -> Option<(usize, String)> {
    let bytes = rest.as_bytes();
    let mut pos = scan_while(bytes, 0, |b| b == b' ' || b == b'\t');
    if rest[pos..].starts_with("export")
        && bytes
            .get(pos + 6)
            .is_some_and(|b| matches!(b, b' ' | b'\t'))
    {
        pos = scan_while(bytes, pos + 6, |b| b == b' ' || b == b'\t');
    }
    if pos >= bytes.len() || !bytes[pos].is_ascii_uppercase() {
        return None;
    }
    let key_end = scan_while(bytes, pos, |b| {
        b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_'
    });
    if bytes.get(key_end) != Some(&b'=') {
        return None;
    }
    let key = &rest[pos..key_end];
    if key != "DATABASE_URL" && !ENV_SUFFIXES.iter().any(|s| key.ends_with(s)) {
        return None;
    }
    let val_start = key_end + 1;
    let line_end = rest[val_start..]
        .find(['\n', '\r'])
        .map_or(rest.len(), |n| val_start + n);
    let raw = &rest[val_start..line_end];
    let (inner, consumed) = match raw.as_bytes().first().copied() {
        Some(q @ (b'"' | b'\'')) => {
            let close = raw[1..].find(q as char)?;
            (&raw[1..1 + close], val_start + 2 + close)
        }
        Some(_) => {
            let end = raw
                .find(|c: char| c.is_ascii_whitespace() || matches!(c, '#' | ';'))
                .unwrap_or(raw.len());
            let val = &raw[..end];
            if val.contains('(') || val.contains(')') {
                return None;
            }
            (val, val_start + end)
        }
        None => return None,
    };
    if inner.len() < 8 || is_placeholder(inner) {
        return None;
    }
    Some((
        consumed,
        format!("{}[REDACTED:env_secret]", &rest[..val_start]),
    ))
}

/// Match `Authorization: Bearer <token>` (token >= 20 non-whitespace chars).
pub(super) fn match_bearer(rest: &str) -> Option<(usize, &'static str)> {
    let bytes = rest.as_bytes();
    if !starts_ignore_case(bytes, b"authorization:") {
        return None;
    }
    let pos = scan_while(bytes, 14, |b| b == b' ' || b == b'\t');
    if !starts_ignore_case(&bytes[pos..], b"bearer")
        || !bytes
            .get(pos + 6)
            .is_some_and(|b| matches!(b, b' ' | b'\t'))
    {
        return None;
    }
    let tok_start = scan_while(bytes, pos + 6, |b| b == b' ' || b == b'\t');
    let tok_end = scan_while(bytes, tok_start, |b| {
        b.is_ascii_graphic()
            && !matches!(
                b,
                b'"' | b'\'' | b',' | b';' | b'}' | b']' | b')' | b'<' | b'>'
            )
    });
    let token = &rest[tok_start..tok_end];
    if token.len() < 20 || is_placeholder(token) {
        return None;
    }
    Some((tok_end, "Authorization: Bearer [REDACTED:bearer_token]"))
}

/// Match credentialed URIs, preserving scheme, username and host.
pub(super) fn match_uri(rest: &str) -> Option<(usize, String)> {
    let bytes = rest.as_bytes();
    let scheme = URI_SCHEMES
        .iter()
        .find(|s| starts_ignore_case(bytes, s.as_bytes()))?;
    let auth_start = scheme.len();
    let auth_end = scan_while(bytes, auth_start, |b| {
        !b.is_ascii_whitespace()
            && !matches!(
                b,
                b'/' | b'?' | b'#' | b'"' | b'\'' | b')' | b']' | b'}' | b'>' | b','
            )
    });
    let auth = &rest[auth_start..auth_end];
    let at = auth.rfind('@')?;
    if auth[at + 1..].is_empty() {
        return None;
    }
    let userinfo = &auth[..at];
    let colon = userinfo.find(':')?;
    let (user, pass) = (&userinfo[..colon], &userinfo[colon + 1..]);
    if user.is_empty()
        || pass.len() < 4
        || pass.starts_with("[REDACTED:")
        || matches!(pass.as_bytes().first(), Some(b'<' | b'$' | b'{'))
    {
        return None;
    }
    Some((
        auth_start + at,
        format!("{}[REDACTED:password]", &rest[..auth_start + colon + 1]),
    ))
}
