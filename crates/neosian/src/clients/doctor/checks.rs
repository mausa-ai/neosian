//! Local diagnostic checks for `neosian doctor`.

use super::Check;
use crate::clients::context::{CLIENTS, Context};
use crate::clients::{diagnostics, recording, status};
use crate::profile::resolve::Resolved;
use crate::{home, shape, version};
use std::path::Path;
use std::time::SystemTime;

pub(super) fn binary(context: &Context) -> Check {
    let install = diagnostics::installation(context);
    let paths = shape::paths(&context.env, &context.cwd);
    let shadow = shape::shadowing(&paths);
    let shape_kind = shape::kind(&context.env);
    let warnings = install["warnings"].as_array().map_or(0, Vec::len);
    if !shadow.is_empty() || warnings > 0 {
        Check::warn(
            "binary",
            format!(
                "v{} ({shape_kind}) with {} PATH installation(s)",
                version::VERSION,
                paths.len()
            ),
            "binary_shadowed",
            "multiple neosian binaries on PATH; remove older copies or pass an absolute path",
        )
    } else {
        Check::ok("binary", format!("v{} ({shape_kind})", version::VERSION))
    }
}

pub(super) fn login(home: &Path) -> Check {
    let state = match crate::login::local::state(home) {
        Ok(Some(state)) => state,
        Ok(None) => return Check::ok("login", "local mode (not signed in to a cloud host)"),
        Err(_) => {
            return Check::fail(
                "login",
                "machine login state is unreadable or interrupted",
                "login_state_error",
                "run neosian login --refresh to recover",
            );
        }
    };
    let Ok(report) = crate::login::local::status(home, &state) else {
        return Check::fail(
            "login",
            "machine credential cannot be verified",
            "credential_error",
            "run neosian login",
        );
    };
    let host_name = report["name"].as_str().unwrap_or("cloud");
    let machine = report["device"]["name"]
        .as_str()
        .or(report["token_name"].as_str())
        .unwrap_or("unnamed machine");
    if report["connected"] != true {
        Check::fail(
            "login",
            format!("{host_name} disconnected (machine: {machine})"),
            "credential_invalid",
            "run neosian login",
        )
    } else if report["expires_soon"] == true {
        Check::warn(
            "login",
            format!("{host_name} connected, credential expires soon (machine: {machine})"),
            "credential_expiring",
            "run neosian login to renew",
        )
    } else {
        Check::ok(
            "login",
            format!("connected to {host_name} (machine: {machine})"),
        )
    }
}

pub(super) fn workspace(selected: Option<&Resolved>, cwd: &Path) -> Check {
    if let Some(selected) = selected {
        let capture = format!("{:?}", selected.profile.capture.mode).to_ascii_lowercase();
        match selected.conflicts(false).and_then(|()| selected.check()) {
            Ok(()) => Check::ok(
                "workspace",
                format!("profile {} (capture {capture})", selected.name),
            ),
            Err(_) => Check::fail(
                "workspace",
                format!("profile {} is not ready (capture {capture})", selected.name),
                "profile_not_ready",
                "run neosian status --verbose or neosian login --refresh",
            ),
        }
    } else {
        match home::project_mounts(cwd) {
            Ok(mounts) => Check::ok(
                "workspace",
                format!("local store ({} mounts)", mounts.len()),
            ),
            Err(_) => Check::fail(
                "workspace",
                "local mount layout could not be resolved",
                "mounts_error",
                "check directory name or pass --profile",
            ),
        }
    }
}

pub(super) fn agents(context: &Context) -> Check {
    let (mut installed, mut wired) = (0usize, 0usize);
    let mut issues = Vec::new();
    for client in CLIENTS {
        let row = status::client_status(client, context);
        if row["installed"] != true {
            continue;
        }
        installed += 1;
        // An account with messages only records nothing, so it has no hooks.
        let chats_only = row["registrations"]["mcp"]["storage"]["kind"] == "chats";
        let ok = row["mcp_registered"] == true
            && (row["hooks_present"] == true || chats_only)
            && row["interpreter_resolves"] != false
            && !row["two_servers"].as_array().is_some_and(|a| !a.is_empty())
            && !row["hook_files"].as_array().is_some_and(|a| a.len() >= 2);
        if ok {
            wired += 1;
        } else {
            issues.push(client);
        }
    }
    if installed == 0 {
        Check::warn(
            "agents",
            "no supported agents detected",
            "no_agents",
            "install a supported agent or run neosian setup --client <name>",
        )
    } else if issues.is_empty() {
        Check::ok(
            "agents",
            format!("{wired}/{installed} installed agents wired (MCP + hooks ok)"),
        )
    } else {
        Check::warn(
            "agents",
            format!(
                "{wired}/{installed} installed agents ready; needs attention: {}",
                issues.join(", ")
            ),
            "agent_setup_issues",
            "run neosian setup --check or neosian setup --write",
        )
    }
}

pub(super) fn spool(home: &Path, selected: Option<&Resolved>) -> Check {
    let Some(report) = recording::report(home, selected, SystemTime::now()) else {
        return Check::ok("spool", "clean (no pending or held turns)");
    };
    let mut pending = report["unattributed"]["pending"]["turns"]
        .as_u64()
        .unwrap_or(0);
    let mut held = report["unattributed"]["held"]["turns"]
        .as_u64()
        .unwrap_or(0);
    let (mut blocked, mut failing) = (0usize, 0usize);
    for dest in report["destinations"].as_array().into_iter().flatten() {
        pending += dest["pending"]["turns"].as_u64().unwrap_or(0);
        held += dest["held"]["turns"].as_u64().unwrap_or(0);
        match dest["state"].as_str() {
            Some("blocked") => blocked += 1,
            Some("failing") => failing += 1,
            _ => {}
        }
    }
    if blocked > 0 || failing > 0 {
        Check::fail(
            "spool",
            format!(
                "{blocked} blocked, {failing} failing destination(s); {pending} pending, {held} held"
            ),
            "recording_blocked",
            "run neosian status for details or neosian record retry",
        )
    } else if held > 0 {
        Check::warn(
            "spool",
            format!("{held} held turn(s), {pending} pending"),
            "turns_held",
            "run neosian record held to inspect, retry or discard",
        )
    } else if pending > 0 {
        Check::ok("spool", format!("{pending} pending turn(s) queued to land"))
    } else {
        Check::ok("spool", "clean (no pending or held turns)")
    }
}
