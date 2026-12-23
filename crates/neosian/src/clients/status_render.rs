//! Text rendering for `neosian status` (compact by default, detailed with `--verbose`).

use crate::version;
use serde_json::Value;
use std::io::{self, Write};

fn string<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("-")
}

fn format_scopes(status: &Value) -> String {
    status["scopes"]
        .as_object()
        .map(|s| {
            s.iter()
                .map(|(k, v)| format!("{k} = {}", v.as_str().unwrap_or("-")))
                .collect::<Vec<_>>()
                .join("  ")
        })
        .unwrap_or_else(|| string(status, "scopes_error").into())
}

fn short_conversation(id: &str) -> String {
    crate::record::held::short_handle(id).map_or_else(|| id.to_string(), str::to_string)
}

fn client_cells(client: &Value, verbose: bool) -> Vec<String> {
    let flag = |k: &str, on: &str, off: &str| if client[k] == true { on } else { off }.to_string();
    let mut cells = vec![
        flag("mcp_registered", "mcp ok", "mcp -"),
        flag("hooks_present", "hooks ok", "hooks -"),
    ];
    if let Some(level) = client["level"].as_str() {
        cells.push(format!("level {level}"));
    }
    let both = client["two_servers"]
        .as_array()
        .is_some_and(|p| !p.is_empty());
    match client["name"].as_str() {
        _ if both => cells.push(super::rename::text::get("on_both")),
        Some(super::naming::NEW) => cells.push(super::rename::text::get("on_new")),
        Some(_) => cells.push(super::rename::text::get("on_old")),
        None => {}
    }
    if client["mcp_shadowed_by"].is_string() {
        cells.push(format!(
            "user MCP overridden by shared {}",
            string(client, "mcp_shadowed_by")
        ));
    }
    if !verbose {
        let storage = match &client["registrations"]["hooks"]["storage"] {
            v if !v.is_null() => v,
            _ => &client["registrations"]["mcp"]["storage"],
        };
        if let Some(capture) = storage["capture"].as_str() {
            cells.push(format!("capture {capture}"));
        }
        if storage["ready"] == false {
            cells.push("storage not ready".into());
        }
    } else if let Some(delivery) = client["message_delivery"]
        .as_array()
        .filter(|d| !d.is_empty())
    {
        let joined = delivery
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        cells.push(format!("messages {joined}"));
    }
    match client["interpreter_resolves"].as_bool() {
        Some(true) if verbose => cells.push(format!("{} ok", string(client, "executable_kind"))),
        Some(false) => cells.push(format!(
            "{} missing: {}",
            string(client, "executable_kind"),
            string(client, "interpreter")
        )),
        _ => {}
    }
    cells
}

fn render_login(login: &Value, verbose: bool, out: &mut impl Write) -> io::Result<()> {
    let state = if login["connected"] == true {
        "connected"
    } else {
        "disconnected"
    };
    if verbose {
        writeln!(
            out,
            "login     {}  {}  {}  credential from {}  connected {}",
            string(login, "name"),
            string(&login["account"], "email"),
            string(login, "state_url"),
            string(login, "credential_source"),
            login["connected"]
        )?;
        if let Some(name) = login["device"]["name"].as_str() {
            writeln!(out, "device    {name}  {}", string(&login["device"], "id"))?;
        }
        writeln!(out, "refreshed {}", string(login, "refreshed_at"))?;
        if let Some(expiry) = login["expires_at"].as_str() {
            writeln!(out, "expires   {expiry}")?;
        } else if login["token_name"].is_string() {
            writeln!(out, "expires   never")?;
        }
    } else {
        writeln!(
            out,
            "login     {}  {}  ({state})",
            string(login, "name"),
            string(&login["account"], "email")
        )?;
        if let Some(name) = login["device"]["name"]
            .as_str()
            .or(login["token_name"].as_str())
        {
            writeln!(out, "machine   {name}")?;
        }
    }
    if login["expires_soon"] == true {
        writeln!(
            out,
            "note      This credential expires soon; run neosian login."
        )?;
    }
    Ok(())
}

fn render_header(status: &Value, verbose: bool, out: &mut impl Write) -> io::Result<()> {
    let running = status["installation"]["running"].as_str().unwrap_or("-");
    if verbose {
        writeln!(
            out,
            "neosian {}  {}  upgrade: {}",
            version::VERSION,
            string(status, "shape"),
            string(status, "upgrade")
        )?;
        super::setup_check::render_installation(&status["installation"], out)?;
    } else {
        writeln!(
            out,
            "neosian {}  {}  running {running}",
            version::VERSION,
            string(status, "shape")
        )?;
        for warning in status["installation"]["warnings"]
            .as_array()
            .into_iter()
            .flatten()
        {
            writeln!(out, "note      {}", warning.as_str().unwrap_or(""))?;
        }
    }
    if let Some(login) = status.get("login") {
        render_login(login, verbose, out)?;
    }
    if let Some(profile) = status.get("profile") {
        let ready = if profile["ready"] == true {
            "ready"
        } else {
            "not ready"
        };
        writeln!(
            out,
            "workspace {}  capture {}  ({ready})",
            string(profile, "profile"),
            string(profile, "capture")
        )?;
        if let Some(issue) = profile["issue"].as_str() {
            writeln!(out, "profile   {issue}")?;
        }
    }
    let exists = |key| {
        if status[key] == true {
            "exists"
        } else {
            "missing"
        }
    };
    if verbose || (status.get("login").is_none() && status.get("profile").is_none()) {
        writeln!(
            out,
            "home      {}  ({})",
            string(status, "home"),
            exists("home_exists")
        )?;
    }
    if verbose || status["config_error"].is_string() {
        writeln!(
            out,
            "config    {}  ({})",
            string(status, "config_path"),
            status["config_error"]
                .as_str()
                .unwrap_or(exists("config_exists"))
        )?;
    }
    writeln!(out, "scopes    {}", format_scopes(status))
}

fn render_clients(status: &Value, verbose: bool, out: &mut impl Write) -> io::Result<()> {
    writeln!(out, "clients")?;
    let clients = status["clients"].as_array().map_or(&[][..], Vec::as_slice);
    let mut installed = 0usize;
    let mut omitted = 0usize;
    for client in clients {
        let name = string(client, "client");
        if client["installed"] != true {
            if verbose {
                writeln!(
                    out,
                    "  {name:<12}not installed; searched {}",
                    string(client, "searched_directory")
                )?;
            } else {
                omitted += 1;
            }
            continue;
        }
        installed += 1;
        let cells = client_cells(client, verbose);
        writeln!(out, "  {name:<12}{}", cells.join("  "))?;
        for line in client["two_servers_text"].as_array().into_iter().flatten() {
            writeln!(out, "  {:<12}{}", "", line.as_str().unwrap_or(""))?;
        }
        if verbose {
            super::setup_check::render_registrations(client, out)?;
        }
    }
    if !verbose {
        if installed == 0 {
            writeln!(
                out,
                "  none detected (run neosian setup --write, or pass --verbose for searched paths)"
            )?;
        } else if omitted > 0 {
            writeln!(
                out,
                "  ({omitted} other clients not installed; pass --verbose for full details)"
            )?;
        }
    }
    Ok(())
}

fn render_session(status: &Value, verbose: bool, out: &mut impl Write) -> io::Result<()> {
    let s = &status["last_session"];
    let has_profile = status.get("profile").is_some();
    if s.is_object() {
        let conv = if verbose || !has_profile {
            string(s, "conversation").to_string()
        } else {
            short_conversation(string(s, "conversation"))
        };
        let suffix = if has_profile {
            String::new()
        } else {
            format!("  (/project/{})", string(s, "path"))
        };
        return writeln!(
            out,
            "session   {} {}  {}{suffix}",
            string(s, "agent"),
            conv,
            string(s, "updated_at")
        );
    }
    let msg = match (has_profile, status["profile"]["capture"].as_str()) {
        (true, Some("off")) => "remote (capture off on this machine)",
        (true, _) => "stored remotely (no turns landed from this machine yet)",
        (false, _) => "none recorded",
    };
    writeln!(out, "session   {msg}")
}

pub fn render(status: &Value, verbose: bool, out: &mut impl Write) -> io::Result<()> {
    render_header(status, verbose, out)?;
    render_clients(status, verbose, out)?;
    render_session(status, verbose, out)?;
    super::recording::render(status, out)?;
    for note in status["double_fire"]
        .as_array()
        .unwrap()
        .iter()
        .chain(status["shadowing"].as_array().unwrap())
    {
        writeln!(out, "note      {}", note.as_str().unwrap())?;
    }
    writeln!(out, "update    mode {}", string(status, "update_mode"))
}
