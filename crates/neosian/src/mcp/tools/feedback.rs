//! The `report_feedback` MCP tool: submits scrubbed, bounded product feedback
//! to a connected neosian host advertising a same-origin `feedback_endpoint`.

use std::time::Duration;

use serde_json::{Map, Value, json};

use super::{Outcome, Tool, text};
use crate::assets::{FEEDBACK, folded, mapping, quoted, render};
use crate::login::local::MachineCredential;
use crate::mcp::schema::{Field, Kind, Presence};
use crate::mcp::server::Server;
use crate::profile::files::Endpoint;
use crate::record::scrub::scrub_text;
use crate::remote::selection::Selection;
use crate::store::grammar::Actor;
use crate::text::{head, len, strip};

pub const NAME: &str = "report_feedback";
const KINDS: [&str; 3] = ["bug", "friction", "feature"];
const fn field(name: &'static str, kind: Kind, presence: Presence) -> Field {
    Field {
        name,
        kind,
        presence,
    }
}

const FIELDS: [Field; 4] = [
    field("kind", Kind::Literal(&KINDS), Presence::Required),
    field("summary", Kind::Str, Presence::Required),
    field("tool", Kind::Str, Presence::Optional),
    field("error_code", Kind::Str, Presence::Optional),
];

pub enum Auth {
    #[cfg(test)]
    Static(String),
    Machine(MachineCredential),
}

#[cfg(test)]
impl From<&str> for Auth {
    fn from(token: &str) -> Self {
        Self::Static(token.to_string())
    }
}

impl From<MachineCredential> for Auth {
    fn from(cred: MachineCredential) -> Self {
        Self::Machine(cred)
    }
}

pub struct Config {
    endpoint: String,
    auth: Auth,
    client: String,
}

impl Config {
    pub(crate) fn new(endpoint: String, auth: Auth, client: String) -> Self {
        Self {
            endpoint,
            auth,
            client,
        }
    }

    fn token(&self) -> Result<String, String> {
        match &self.auth {
            #[cfg(test)]
            Auth::Static(token) => Ok(token.clone()),
            Auth::Machine(cred) => cred.token(),
        }
    }
}

pub fn tool() -> Tool {
    Tool {
        name: NAME,
        description: folded(FEEDBACK, "tool").expect("feedback.yaml carries the tool"),
        params: mapping(FEEDBACK, "params").expect("feedback.yaml carries the params"),
        fields: &FIELDS,
        read_only: false,
        destructive: false,
        call,
    }
}

fn say(key: &str, vars: &[(&str, &str)]) -> String {
    render(
        &quoted(FEEDBACK, key).unwrap_or_else(|| panic!("feedback.yaml carries {key}")),
        vars,
    )
}

fn parse_origin(text: &str) -> Result<(&'static str, String, u16), String> {
    if text.chars().any(char::is_control) {
        return Err("feedback URL must not contain control characters".into());
    }
    let uri = text
        .parse::<ureq::http::Uri>()
        .map_err(|_| "invalid feedback URL")?;
    let host = uri.host().ok_or("feedback URL must be absolute")?;
    if uri.authority().is_none_or(|a| a.as_str().contains('@'))
        || text.contains(['\\', '#'])
        || host.contains('%')
        || uri.query().is_some()
    {
        return Err("feedback URL must exclude credentials, queries, and fragments".into());
    }
    let lower = host.to_ascii_lowercase();
    match uri.scheme_str() {
        Some("https") => Ok(("https", lower, uri.port_u16().unwrap_or(443))),
        Some("http") if matches!(lower.as_str(), "127.0.0.1" | "localhost" | "[::1]") => {
            Ok(("http", lower, uri.port_u16().unwrap_or(80)))
        }
        _ => Err("feedback URL requires HTTPS (or loopback HTTP for tests)".into()),
    }
}

pub fn validate_url(url: &str) -> Result<(), String> {
    parse_origin(url).map(|_| ())
}

pub fn validate_origin(origin: &str, url: &str) -> Result<(), String> {
    if parse_origin(origin)? != parse_origin(url)? {
        return Err("feedback endpoint must share the host origin".into());
    }
    Ok(())
}

/// Wire feedback only for non-pinned cloud-logged-in profiles with a remote
/// HTTP binding, same-origin `feedback_endpoint`, and a currently valid token.
pub(crate) fn from_selection(
    selected: &Selection,
    actor: &Actor,
    pinned: bool,
) -> Option<(String, MachineCredential, String)> {
    let Selection::Profile(resolved) = (!pinned).then_some(selected)? else {
        return None;
    };
    let state = resolved.login.as_ref()?;
    let remote = resolved
        .bindings
        .values()
        .any(|b| matches!(b.endpoint, Endpoint::Http { .. }));
    let endpoint = remote.then(|| state.feedback_endpoint()).flatten()?;
    validate_origin(&state.host, endpoint).ok()?;
    validate_origin(&state.state_url, endpoint).ok()?;
    let cred = resolved.machine_credential()?;
    cred.token().ok()?;
    let client = actor
        .as_str()
        .strip_prefix("mcp:")
        .unwrap_or(actor.as_str());
    Some((endpoint.into(), cred, client.into()))
}

fn short(raw: Option<&str>, field: Option<&str>) -> Result<Option<String>, Outcome> {
    let trimmed = strip(raw.unwrap_or_default());
    if trimmed.is_empty() {
        return Ok(None);
    }
    if let Some(name) = field
        && len(trimmed) > 64
    {
        return Err(Outcome::fail(say(
            "field_length",
            &[("field", name), ("len", &len(trimmed).to_string())],
        )));
    }
    Ok(Some(head(&scrub_text(trimmed).0, 64).to_string()))
}

fn send(endpoint: &str, token: &str, payload: &Value) -> Outcome {
    let mut builder = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_global(Some(Duration::from_secs(10)));
    if endpoint.starts_with("https://") {
        let Ok(tls) = crate::remote::tls() else {
            return Outcome::fail(say("unreachable", &[("error", "TLS roots unavailable")]));
        };
        builder = builder.tls_config(tls);
    }
    match builder
        .build()
        .new_agent()
        .post(endpoint)
        .header("Authorization", format!("Bearer {token}"))
        .header("User-Agent", format!("neosian/{}", crate::version::VERSION))
        .send_json(payload)
    {
        Ok(mut resp) => match resp.status().as_u16() {
            200..=202 => match extract_id(&mut resp) {
                Some(id) => Outcome::ok(say("submitted", &[("id", &id)])),
                None => Outcome::ok(say("submitted_no_id", &[])),
            },
            429 => Outcome::fail(say("rate_limited", &[])),
            401 | 403 => Outcome::fail(say("unauthorized", &[])),
            code => Outcome::fail(say("rejected", &[("status", &code.to_string())])),
        },
        Err(err) => {
            let reason = match err {
                ureq::Error::Timeout(_) => "request timed out",
                ureq::Error::HostNotFound => "host not found",
                ureq::Error::ConnectionFailed => "connection failed",
                ureq::Error::Tls(_) => "TLS verification failed",
                _ => "network error",
            };
            Outcome::fail(say("unreachable", &[("error", reason)]))
        }
    }
}

fn extract_id(resp: &mut ureq::http::Response<ureq::Body>) -> Option<String> {
    let data: Value = resp
        .body_mut()
        .with_config()
        .limit(65_536)
        .read_json()
        .ok()?;
    let raw = match data.get("id")? {
        Value::String(s) => s.as_str().into(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let s = strip(&raw);
    (!s.is_empty() && len(s) <= 128 && !s.chars().any(char::is_control)).then(|| s.to_string())
}

fn call(server: &Server, arguments: &Map<String, Value>) -> Outcome {
    let Some(config) = server.feedback() else {
        return Outcome::fail(say("not_configured", &[]));
    };
    if let Err(reason) = validate_url(&config.endpoint) {
        return Outcome::fail(reason);
    }
    let raw = strip(text(arguments, "summary").unwrap_or_default());
    if !(10..=2000).contains(&len(raw)) {
        return Outcome::fail(say("summary_length", &[("len", &len(raw).to_string())]));
    }
    let (tool_name, error_code) = match (
        short(text(arguments, "tool"), Some("tool")),
        short(text(arguments, "error_code"), Some("error_code")),
    ) {
        (Ok(t), Ok(e)) => (t, e),
        (Err(r), _) | (_, Err(r)) => return r,
    };
    let token = match config.token() {
        Ok(token) if !token.is_empty() => token,
        Ok(_) => return Outcome::fail(say("unauthorized", &[])),
        Err(reason) => return Outcome::fail(reason),
    };
    let payload = json!({
        "kind": text(arguments, "kind").unwrap_or_default(),
        "summary": head(&scrub_text(raw).0, 2000),
        "tool": tool_name,
        "error_code": error_code,
        "client": short(Some(&config.client), None).ok().flatten(),
        "neosian_version": crate::version::VERSION,
        "platform": format!("{}/{}", std::env::consts::OS, std::env::consts::ARCH),
    });
    send(&config.endpoint, &token, &payload)
}

#[cfg(test)]
#[path = "feedback_tests.rs"]
mod tests;
