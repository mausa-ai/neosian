//! `status`: read-only findings across both registration levels (§30.1).

use super::{
    chat_notices,
    context::{CLIENTS, Context},
    diagnostics, hooks, runner, status_page, status_render, status_session, targets,
};
use crate::{config, home, memory::mounts::Refusal, shape, version};
use clap::Args;
use serde_json::{Value, json};
use std::io::{self, Write};
use std::path::Path;
use std::time::SystemTime;

#[derive(Args)]
pub struct Status {
    /// Inspect this profile instead of the directory's default selection.
    #[arg(long)]
    profile: Option<String>,
    /// One JSON object on stdout.
    #[arg(long)]
    json: bool,
    /// Show uninstalled clients, full binary paths and raw registration details.
    #[arg(short = 'v', long)]
    verbose: bool,
    /// Override a client's configuration directory (`CLIENT=DIR`).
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
    if chat_notices::takes(client, "user") {
        // Absent on a machine that has nothing to do with chats.
        let chat = chat_notices::status(client, context);
        if (chat["installed"] == true && chat_notices::wakes(client))
            || crate::profile::files::home().is_ok_and(|home| crate::chat::machine::offered(&home))
        {
            result["chat"] = chat;
        }
    }
    if client == "codex" {
        result["skills"] = super::codex_skills::status(context);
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
        session = status_session::profile(&root, selected);
    } else {
        match home::project_mounts(&context.cwd) {
            Ok(mounts) => {
                scopes = json!({});
                for mount in &mounts {
                    scopes[format!("/{}", mount.path)] = json!(mount.scope);
                }
                session = status_session::local(&root, &mounts[1].scope);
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
    } else if args.verbose {
        status_render::render(&status, out)?;
    } else {
        status_page::render(&status, &root, out)?;
    }
    Ok(0)
}
