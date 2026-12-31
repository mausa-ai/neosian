use super::host::{self, Discovery, Result};
use super::output::{View, host as display, say};
use super::shown;
use super::terminal::clean;
use crate::chat::machine::NewKey;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{IsTerminal, Write},
    process::Stdio,
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize)]
pub struct Credential {
    pub credential_format: u32,
    pub host: String,
    pub revocation_endpoint: String,
    pub account_id: String,
    pub token: String,
    pub token_id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    /// What the machine document said about the import; never stored.
    #[serde(skip)]
    pub import_approved: bool,
}

#[derive(Deserialize)]
struct Started {
    device_code: String,
    user_code: String,
    verification_uri: String,
    verification_uri_complete: String,
    expires_in: u64,
    interval: u64,
}

#[derive(Deserialize)]
struct Minted {
    secret: String,
    id: String,
    name: String,
    expires_at: Option<String>,
}

pub fn token_ok(token: &str) -> bool {
    !token.is_empty() && token.len() <= 8192 && token.bytes().all(|b| b.is_ascii_graphic())
}

pub(crate) fn open_browser(url: &str) {
    if !std::io::stdin().is_terminal() || std::env::var_os("SSH_CONNECTION").is_some() {
        return;
    }
    #[cfg(target_os = "macos")]
    let cmd = "open";
    #[cfg(target_os = "windows")]
    let cmd = "rundll32";
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let cmd = {
        if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
            return;
        }
        "xdg-open"
    };
    let mut command = std::process::Command::new(cmd);
    #[cfg(target_os = "windows")]
    command.arg("url.dll,FileProtocolHandler");
    let _ = command
        .arg(url)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::null())
        .spawn();
}

/// Clean a raw hostname candidate: first line, trimmed, trailing `.local`
/// removed, and validated through `host::display`.
pub(crate) fn sanitize_machine_name(raw: &str) -> Option<String> {
    let first = raw.lines().next()?.trim();
    let stripped = if first.len() >= 6 && first[first.len() - 6..].eq_ignore_ascii_case(".local") {
        first[..first.len() - 6].trim()
    } else {
        first
    };
    host::display(stripped, 128).then(|| stripped.to_string())
}

fn cmd_hostname(program: &str, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    sanitize_machine_name(&text)
}

fn env_hostname(keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        std::env::var(key)
            .ok()
            .and_then(|v| sanitize_machine_name(&v))
    })
}

fn machine_name_from(candidates: &[Option<String>]) -> String {
    candidates
        .iter()
        .find_map(|c| c.as_deref().and_then(sanitize_machine_name))
        .unwrap_or_else(|| "this machine".into())
}

/// Determine a human-readable machine name from the OS rather than relying
/// only on shell-exported `$HOSTNAME` (which macOS zsh omits).
pub(crate) fn machine_name() -> String {
    #[cfg(target_os = "macos")]
    let found = cmd_hostname("scutil", &["--get", "LocalHostName"])
        .or_else(|| cmd_hostname("hostname", &["-s"]))
        .or_else(|| cmd_hostname("hostname", &[]))
        .or_else(|| env_hostname(&["HOSTNAME", "HOST"]));

    #[cfg(all(unix, not(target_os = "macos")))]
    let found = std::fs::read_to_string("/etc/hostname")
        .ok()
        .and_then(|s| sanitize_machine_name(&s))
        .or_else(|| cmd_hostname("hostname", &["-s"]))
        .or_else(|| cmd_hostname("hostname", &[]))
        .or_else(|| env_hostname(&["HOSTNAME"]));

    #[cfg(target_os = "windows")]
    let found = env_hostname(&["COMPUTERNAME"]).or_else(|| cmd_hostname("hostname", &[]));

    #[cfg(not(any(unix, target_os = "windows")))]
    let found = env_hostname(&["HOSTNAME", "COMPUTERNAME"]);

    machine_name_from(&[found])
}

pub fn authorize(
    agent: &ureq::Agent,
    host: &str,
    doc: &Discovery,
    json_output: bool,
    (intent, chat): (Option<Value>, Option<&NewKey>),
    out: &mut impl Write,
    ui: &mut View<impl Write>,
) -> Result<Credential> {
    let machine = machine_name();
    let name: String = format!("neosian on {machine} ({})", std::env::consts::OS)
        .chars()
        .take(64)
        .collect();
    // The totals of this home's memory, for the choice on the approval page.
    let mut start = json!({"name":name,"scopes":doc.scopes});
    if let Some(counts) = intent {
        start["import"] = counts;
    }
    if doc.computer_endpoint.is_some() {
        start["computer"] = json!(super::computer::this());
    }
    if super::updates::asked(doc) {
        start["updates"] = json!(true);
    }
    let mut response = host::post(agent, &doc.device_authorization_endpoint, start)?;
    host::status(&response, &[201, 200])?;
    let mut grant: Started = host::body(&mut response)?;
    host::endpoint(host, &grant.verification_uri, true)?;
    host::endpoint(host, &grant.verification_uri_complete, true)?;
    if !(1..=3600).contains(&grant.expires_in)
        || grant.interval == 0
        || !host::display(&grant.user_code, 64)
        || !token_ok(&grant.device_code)
    {
        return Err("invalid device authorization response".into());
    }
    if let Some(key) = chat {
        // This machine's messaging key, which the browser keeps to itself.
        grant.verification_uri_complete.push_str(&key.fragment());
    }
    let code = say("approve_code");
    let told = if ui.rich() {
        shown::approve(
            ui,
            &clean(&grant.verification_uri_complete, 2048, false),
            &display(&grant.user_code),
        )
    } else {
        ui.step(&say("step_approve"))
            .and_then(|()| ui.say(&say("approve_open")))
            .and_then(|()| ui.say(&clean(&grant.verification_uri_complete, 2048, false)))
            .and_then(|()| ui.pair(&code, code.len(), &display(&grant.user_code)))
            .and_then(|()| ui.say(&say("approve_wait")))
    };
    told.and_then(|()| ui.flush())
        .map_err(|_| "cannot display verification code")?;
    if json_output {
        writeln!(out, "{}", json!({"event":"device_authorization","verification_uri":grant.verification_uri,
            "verification_uri_complete":grant.verification_uri_complete,"user_code":grant.user_code,"expires_in":grant.expires_in}))
            .and_then(|()| out.flush()).map_err(|_| "cannot display verification code")?;
    }
    open_browser(&grant.verification_uri_complete);
    let deadline = Instant::now() + Duration::from_secs(grant.expires_in);
    let mut interval = grant.interval;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        shown::wait(ui, Duration::from_secs(interval).min(left));
        if Instant::now() >= deadline {
            return Err("device code expired".into());
        }
        let mut response = host::post(
            agent,
            &doc.token_endpoint,
            json!({"device_code":grant.device_code}),
        )?;
        if response.status() == 200 {
            let data: Minted = host::body(&mut response)?;
            if !token_ok(&data.secret)
                || !host::display(&data.name, 128)
                || !host::display(&data.id, 128)
                || data
                    .expires_at
                    .as_ref()
                    .is_some_and(|s| crate::store::time::Stamp::parse(s).is_err())
            {
                return Err("invalid issued credential".into());
            }
            ui.begin();
            return Ok(Credential {
                credential_format: 1,
                host: host.into(),
                revocation_endpoint: doc.revocation_endpoint.clone(),
                account_id: String::new(),
                token: data.secret,
                token_id: data.id,
                name: data.name,
                expires_at: data.expires_at,
                import_approved: false,
            });
        }
        if !response.status().is_client_error() {
            return Err("device poll failed".into());
        }
        let failure: Value = host::body(&mut response)?;
        match failure["code"].as_str().or(failure["error"].as_str()) {
            Some("authorization_pending") => (),
            Some("slow_down") => {
                interval = failure["details"]["interval"]
                    .as_u64()
                    .filter(|n| *n >= interval)
                    .unwrap_or(interval.saturating_add(5))
            }
            Some("access_denied") => return Err("device authorization denied".into()),
            Some("expired_token") => return Err("device code expired".into()),
            _ => return Err("device poll failed".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_local_suffix_and_whitespace() {
        assert_eq!(
            sanitize_machine_name("  Buraks-MacBook-Pro.local\n").as_deref(),
            Some("Buraks-MacBook-Pro")
        );
        assert_eq!(
            sanitize_machine_name("workstation.LOCAL\r\n").as_deref(),
            Some("workstation")
        );
        assert_eq!(
            sanitize_machine_name("dev-box\nignored-line").as_deref(),
            Some("dev-box")
        );
    }

    #[test]
    fn sanitize_rejects_empty_control_chars_and_oversized_names() {
        assert_eq!(sanitize_machine_name(""), None);
        assert_eq!(sanitize_machine_name("   \n"), None);
        assert_eq!(sanitize_machine_name(".local"), None);
        assert_eq!(sanitize_machine_name("bad\x07host"), None);
        assert_eq!(sanitize_machine_name(&"a".repeat(129)), None);
        assert_eq!(
            sanitize_machine_name(&"a".repeat(128)),
            Some("a".repeat(128))
        );
    }

    #[test]
    fn machine_name_falls_back_to_this_machine() {
        assert_eq!(
            machine_name_from(&[None, Some("   ".into())]),
            "this machine"
        );
        assert_eq!(
            machine_name_from(&[None, Some("studio.local".into())]),
            "studio"
        );
        let detected = machine_name();
        assert!(
            host::display(&detected, 128),
            "invalid detected name: {detected:?}"
        );
    }
}
