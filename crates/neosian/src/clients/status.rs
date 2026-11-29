//! `status`: read-only findings across both registration levels (§30.1).

use super::{
    context::{CLIENTS, Context},
    diagnostics, hooks, runner, targets,
};
use crate::{config, home, memory::mounts::Refusal, shape, store::FileStore, version};
use clap::Args;
use serde_json::{Value, json};
use std::io::{self, Write};
use std::path::Path;
use std::time::SystemTime;

#[derive(Args)]
pub struct Status {
    #[arg(long)]
    profile: Option<String>,
    #[arg(long)]
    json: bool,
    #[arg(long, value_name = "CLIENT=DIR")]
    at: Vec<String>,
}

type Found = Vec<(String, String, Vec<String>)>;

fn at<'a>(found: &'a Found, level: &str) -> Option<&'a Vec<String>> {
    found.iter().find(|(_, l, _)| l == level).map(|(_, _, a)| a)
}

fn root(argv: Option<&Vec<String>>) -> Option<&str> {
    let argv = argv?;
    argv.iter()
        .position(|s| s == "--root")
        .and_then(|i| argv.get(i + 1))
        .map(String::as_str)
}

pub(super) fn client_status(client: &str, context: &Context) -> Value {
    let mut servers: Found = vec![];
    let mut hooks: Found = vec![];
    for level in ["user", "project"] {
        let target = targets::mcp(client, context, level);
        let path = target.path.display().to_string();
        if let Some(argv) = targets::registered(&target)
            && !servers.iter().any(|(p, _, _)| *p == path)
        {
            servers.push((path, target.level, argv));
        }
        for target in targets::active(client, context, level) {
            let path = target.path.display().to_string();
            if let Some(argv) = hooks::installed(&target)
                && !hooks.iter().any(|(p, _, _)| *p == path)
            {
                hooks.push((path, target.level, argv));
            }
        }
    }
    let server = at(&servers, "project").or_else(|| at(&servers, "user"));
    let hook = at(&hooks, "user").or_else(|| at(&hooks, "project"));
    let interpreter = [server, hook].into_iter().flatten().find_map(|a| a.first());
    let kind = [server, hook]
        .into_iter()
        .flatten()
        .find(|a| !a.is_empty())
        .map(|a| {
            if a.get(1).is_some_and(|v| v == "-m") {
                "interpreter"
            } else {
                "binary"
            }
        });
    let resolves = interpreter.map(|command| {
        if Path::new(command).is_absolute() {
            Path::new(command).is_file()
        } else {
            runner::which(command, &context.env).is_some()
        }
    });
    let user = servers.iter().chain(&hooks).any(|(_, l, _)| l == "user");
    let project = servers.iter().chain(&hooks).any(|(_, l, _)| l == "project");
    let level = match (user, project) {
        (true, true) => Some("both"),
        (true, false) => Some("user"),
        (false, true) => Some("project"),
        _ => None,
    };
    let root = if root(server) == root(hook) {
        root(server)
    } else {
        None
    };
    let delivery = if ["pi", "opencode"].contains(&client)
        && hooks
            .iter()
            .any(|(p, _, _)| std::fs::read_to_string(p).is_ok_and(|s| s.contains("MailboxPoll")))
    {
        vec!["next_activity", "wake"]
    } else if hook.is_some() {
        vec!["next_activity"]
    } else {
        vec![]
    };
    let shadow = if client == "muse-code" && at(&servers, "user").is_some() {
        servers
            .iter()
            .find(|(_, l, _)| l == "project")
            .map(|(p, _, _)| p)
    } else {
        None
    };
    let target = targets::mcp(client, context, "user");
    let mut result = json!({"client": client, "label": target.label, "installed": target.evidence.is_dir(),
        "mcp_registered": server.is_some(), "hooks_present": hook.is_some(), "level": level,
        "hook_files": hooks.iter().map(|(p, _, _)| p).collect::<Vec<_>>(), "interpreter": interpreter,
        "interpreter_resolves": resolves, "executable_kind": kind, "mcp_shadowed_by": shadow, "root": root,
        "message_delivery": delivery, "searched_directory": target.evidence,
        "registrations":{"mcp":diagnostics::registration(server, context),
            "hooks":diagnostics::registration(hook, context)}});
    if client == "claude-code" {
        result["cache"] = super::cache_install::status(context);
    }
    if client == "codex" {
        result["skills"] = super::codex_skills::status(context);
    }
    if super::owned::memory_only(client) {
        result["recording"] = json!(super::owned::RECORDING);
    }
    // Which name the client is on, and two of our servers anywhere it reads,
    // this directory's project files included (§40.53 item 4).
    result["name"] = json!(targets::registration(&target).map(|(key, _)| key));
    let (pairs, lines) =
        super::rename::report::two(super::rename::static_client(client), context, false);
    result["two_servers"] = json!(pairs);
    result["two_servers_text"] = json!(lines);
    result
}

fn last_session(root: &Path, scope: &str) -> Option<Value> {
    if !root.is_dir() {
        return None;
    }
    let store = FileStore::open(root).ok()?;
    let entries = store.list_documents(scope, "sessions/").ok()?;
    let newest = entries
        .iter()
        .rev()
        .filter(|e| !e.redacted)
        .max_by_key(|e| e.updated_at.instant())?;
    let document = store.read(scope, &newest.path).ok()??;
    let agent = document
        .content
        .lines()
        .filter_map(|s| s.strip_prefix("- agent: "))
        .next_back()
        .unwrap_or("-")
        .trim();
    Some(
        json!({"conversation": newest.path.trim_start_matches("sessions/"), "agent": agent,
        "updated_at": newest.updated_at.z(), "path": newest.path}),
    )
}

pub fn run(args: &Status, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let mut context = Context::new()?;
    if let Err(message) = context.locations(&args.at) {
        return crate::cli::usage(args.json, &message, out, err);
    }
    let root = home::home()?;
    let selected = match crate::profile::resolve::selected(args.profile.as_deref(), &context.cwd) {
        Ok(selected) => selected,
        Err(message) => return crate::cli::usage(args.json, &message, out, err),
    };
    let path = root.join("config.toml");
    let mut scopes = Value::Null;
    let mut scopes_error = Value::Null;
    let mut session = None;
    if let Some(selected) = &selected {
        scopes = json!({});
        for mount in &selected.profile.mounts {
            scopes[format!("/{}", mount.path)] = json!(mount.scope);
        }
        scopes_error = json!(
            selected
                .conflicts(false)
                .and_then(|()| selected.check())
                .err()
        );
    } else {
        match home::project_mounts(&context.cwd) {
            Ok(mounts) => {
                scopes = json!({});
                for mount in &mounts {
                    scopes[format!("/{}", mount.path)] = json!(mount.scope);
                }
                session = last_session(&root, &mounts[1].scope);
            }
            Err(error) => {
                scopes_error = json!(match error {
                    Refusal::Usage(s) => s,
                    Refusal::Memory(e) => e.message,
                })
            }
        }
    }
    let loaded = config::read(&path);
    let config_error = loaded.as_ref().err().map(|e| {
        e.to_string()
            .strip_prefix(&format!("{} is ", path.display()))
            .unwrap_or(&e.to_string())
            .to_string()
    });
    let document = loaded.unwrap_or_default();
    let mode = document
        .get("update")
        .and_then(toml::Value::as_table)
        .and_then(|t| t.get("mode"))
        .map(|v| crate::pyfmt::py_str(&serde_json::to_value(v).unwrap()))
        .unwrap_or("off".into());
    let clients: Vec<_> = CLIENTS
        .iter()
        .map(|client| {
            let mut status = client_status(client, &context);
            if selected.is_some() {
                status["profile_support"] = super::settings::support(client);
            }
            status
        })
        .collect();
    let double_fire: Vec<_> = clients.iter().filter_map(|c| {
        let files = c["hook_files"].as_array().unwrap();
        (files.len() >= 2).then(|| format!("{}: the hooks are installed in multiple sources ({} and {}), and each span can land more than once. Run `neosian setup --write` here to keep the one per machine", c["client"].as_str().unwrap(), files[0].as_str().unwrap(), files[1].as_str().unwrap()))
    }).collect();
    let paths = shape::paths(&context.env, &context.cwd);
    let shape = shape::kind(&context.env);
    let mut status = json!({"version": version::VERSION, "home": root, "home_exists": root.is_dir(),
        "config_path": path, "config_exists": path.is_file(), "config_error": config_error,
        "scopes": scopes, "scopes_error": scopes_error,
        "clients": clients, "last_session": session, "one_writer": [], "double_fire": double_fire,
        "shape": shape, "upgrade": shape::upgrade(shape, "<version>"), "update_mode": mode,
        "path_executables": paths, "shadowing": shape::shadowing(&paths),
        "installation":diagnostics::installation(&context)});
    if let Some(login) = crate::login::local::state(&root).map_err(io::Error::other)? {
        status["login"] = crate::login::local::status(&root, &login).map_err(io::Error::other)?;
    }
    if let Some(recording) = super::recording::report(&root, selected.as_ref(), SystemTime::now()) {
        status["recording"] = recording;
    }
    if let Some(selected) = selected {
        status["profile"] = selected.report();
    }
    if args.json {
        writeln!(out, "{status}")?;
    } else {
        render(&status, out)?;
    }
    Ok(0)
}

fn string<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("-")
}

fn render(status: &Value, out: &mut impl Write) -> io::Result<()> {
    if let Some(login) = status.get("login") {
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
        if login["expires_soon"] == true {
            writeln!(out, "This credential expires soon; run neosian login.")?;
        }
    }
    if let Some(profile) = status.get("profile") {
        writeln!(
            out,
            "profile   {}  workspace {}  capture {}  ready {}",
            string(profile, "profile"),
            string(profile, "workspace_id"),
            string(profile, "capture"),
            profile["ready"]
        )?;
        if let Some(issue) = profile["issue"].as_str() {
            writeln!(out, "profile   {issue}")?;
        }
    }
    writeln!(
        out,
        "neosian {}  {}  upgrade: {}",
        version::VERSION,
        string(status, "shape"),
        string(status, "upgrade")
    )?;
    super::setup_check::render_installation(&status["installation"], out)?;
    let exists = |key| {
        if status[key] == true {
            "exists"
        } else {
            "missing"
        }
    };
    writeln!(
        out,
        "home      {}  ({})",
        string(status, "home"),
        exists("home_exists")
    )?;
    writeln!(
        out,
        "config    {}  ({})",
        string(status, "config_path"),
        status["config_error"]
            .as_str()
            .unwrap_or(exists("config_exists"))
    )?;
    let scopes = status["scopes"]
        .as_object()
        .map(|s| {
            s.iter()
                .map(|(k, v)| format!("{k} = {}", v.as_str().unwrap()))
                .collect::<Vec<_>>()
                .join("  ")
        })
        .unwrap_or_else(|| string(status, "scopes_error").into());
    writeln!(out, "scopes    {scopes}\nclients")?;
    for client in status["clients"].as_array().unwrap() {
        let name = string(client, "client");
        if client["installed"] != true {
            writeln!(
                out,
                "  {name:<12}not installed; searched {}",
                string(client, "searched_directory")
            )?;
            continue;
        }
        let mut cells = vec![
            if client["mcp_registered"] == true {
                "mcp registered".into()
            } else {
                "mcp -".into()
            },
            if client["hooks_present"] == true {
                "hooks present".into()
            } else if client["recording"].is_string() {
                "hooks not yet available".into()
            } else {
                "hooks -".into()
            },
            format!("level {}", string(client, "level")),
        ];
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
        let delivery = client["message_delivery"].as_array().unwrap();
        if !delivery.is_empty() {
            cells.push(format!(
                "messages {}",
                delivery
                    .iter()
                    .map(|v| v.as_str().unwrap())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        match client["interpreter_resolves"].as_bool() {
            Some(true) => cells.push(format!("{} ok", string(client, "executable_kind"))),
            Some(false) => cells.push(format!(
                "{} missing: {}",
                string(client, "executable_kind"),
                string(client, "interpreter")
            )),
            _ => {}
        }
        writeln!(out, "  {name:<12}installed  {}", cells.join("  "))?;
        for line in client["two_servers_text"].as_array().into_iter().flatten() {
            writeln!(out, "  {:<12}{}", "", line.as_str().unwrap_or(""))?;
        }
        super::setup_check::render_registrations(client, out)?;
    }
    let s = &status["last_session"];
    if s.is_object() {
        writeln!(
            out,
            "session   {} {}  {}  (/project/{})",
            string(s, "agent"),
            string(s, "conversation"),
            string(s, "updated_at"),
            string(s, "path")
        )?;
    } else {
        writeln!(out, "session   none recorded")?;
    }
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
