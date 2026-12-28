//! Live endpoint reachability probe for `neosian doctor`.

use super::Check;
use crate::profile::files::Endpoint;
use crate::profile::resolve::Resolved;
use crate::record::landing::state::public_url;
use std::path::Path;
use std::time::{Duration, Instant};

fn host_label(url: &str) -> String {
    let cleaned = public_url(url);
    let rest = cleaned
        .split_once("://")
        .map_or(cleaned.as_str(), |(_, r)| r);
    rest.split('/').next().unwrap_or("remote").to_string()
}

fn target_url(base: &str, token: Option<String>) -> (String, Option<String>, String) {
    let base = base.trim_end_matches('/');
    let path = if token.is_some() {
        "v1/capabilities"
    } else {
        "health"
    };
    (format!("{base}/{path}"), token, host_label(base))
}

fn probe_target(
    home: &Path,
    selected: Option<&Resolved>,
) -> Option<(String, Option<String>, String)> {
    if let Ok(Some(state)) = crate::login::local::state(home) {
        return Some(target_url(&state.state_url, state.token(home).ok()));
    }
    for binding in selected?.bindings.values() {
        if let Endpoint::Http { url, token_env } = &binding.endpoint {
            let token = (!token_env.is_empty())
                .then(|| std::env::var(token_env).ok())
                .flatten()
                .filter(|v| !v.is_empty());
            return Some(target_url(url, token));
        }
    }
    None
}

pub(super) fn probe_http(url: &str, token: Option<&str>, host: &str) -> Check {
    let mut builder = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_global(Some(Duration::from_secs(5)));
    if url.starts_with("https://") {
        match crate::remote::tls() {
            Ok(tls) => builder = builder.tls_config(tls),
            Err(_) => {
                return Check::fail(
                    "endpoint",
                    format!("{host} TLS roots unavailable"),
                    "tls_error",
                    "check system CA certificates",
                );
            }
        }
    }
    let agent = builder.build().new_agent();
    let started = Instant::now();
    let mut request = agent.get(url);
    if let Some(bearer) = token {
        request = request.header("Authorization", format!("Bearer {bearer}"));
    }
    match request.call() {
        Ok(response) => {
            let ms = started.elapsed().as_millis() as u64;
            let code = response.status().as_u16();
            let mut check = match code {
                200 => Check::ok("endpoint", format!("{host} reachable ({ms} ms)")).shown(format!(
                    "{host} answers in {}.{} seconds",
                    ms / 1000,
                    ms % 1000 / 100
                )),
                401 | 403 => Check::fail(
                    "endpoint",
                    format!("{host} rejected credential (HTTP {code})"),
                    format!("http_{code}"),
                    "run neosian login",
                )
                .shown(format!("{host} does not accept this machine's sign-in"))
                .run("neosian login"),
                _ => Check::fail(
                    "endpoint",
                    format!("{host} returned HTTP {code}"),
                    format!("http_{code}"),
                    "check service health or retry shortly",
                ),
            };
            check.latency_ms = Some(ms);
            check
        }
        Err(_) => {
            let ms = started.elapsed().as_millis() as u64;
            let mut check = Check::fail(
                "endpoint",
                format!("{host} unreachable"),
                "unreachable",
                "check network connectivity, DNS or proxy settings",
            );
            check.latency_ms = Some(ms);
            check
        }
    }
}

pub(super) fn endpoint(home: &Path, selected: Option<&Resolved>, offline: bool) -> Check {
    if offline {
        return Check::skip("endpoint", "skipped (--offline)").shown("not tried (--offline)");
    }
    let Some((url, token, host)) = probe_target(home, selected) else {
        return Check::skip("endpoint", "local FileStore (no remote endpoint)");
    };
    probe_http(&url, token.as_deref(), &host)
}
