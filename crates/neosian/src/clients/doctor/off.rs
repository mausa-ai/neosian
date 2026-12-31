//! What is switched off on this machine, by a person or by default. None of it is
//! a fault. But someone who set neosian up by hand, or long ago, otherwise only
//! notices that nothing happens.

use super::Check;
use crate::chat::machine;
use crate::clients::selection;
use crate::messaging::{glance, waking};
use serde_json::Value;
use std::path::Path;

fn off(
    name: &'static str,
    summary: impl Into<String>,
    code: &str,
    hint: impl Into<String>,
) -> Check {
    Check {
        name,
        status: "off",
        summary: summary.into(),
        latency_ms: None,
        code: Some(code.into()),
        hint: Some(hint.into()),
        shown: None,
        run: vec![],
    }
}

pub(super) fn checks(rows: &[Value], home: &Path, offline: bool) -> Vec<Check> {
    let mut found = vec![];
    // An account with messages only has no reminders of its own.
    if !machine::messages_only(home) {
        if glance::muted(home) {
            found.push(
                off(
                    "reminders",
                    "due reminders are not shown to sessions",
                    "reminders_muted",
                    "neosian messages unmute shows them again",
                )
                .shown("Due reminders are not shown in sessions")
                .run("neosian messages unmute"),
            );
        }
        if waking::refused(home) {
            found.push(
                off(
                    "waking",
                    "reminders start no turn, on all your machines",
                    "waking_refused",
                    "the switch is on the reminders page in the web app",
                )
                .shown("Reminders do not start a turn, on all your machines"),
            );
        } else if waking::Switch::of(home) == waking::Switch::Off {
            found.push(
                off(
                    "waking",
                    "reminders are shown, but start no turn by themselves",
                    "waking_off",
                    "neosian messages wake-on allows it on this machine",
                )
                .shown("Reminders do not start a turn by themselves")
                .run("neosian messages wake-on"),
            );
        }
    }
    let left = selection::unticked(home);
    found.extend(
        rows.iter()
            .filter(|row| selection::declined(&left, row))
            .map(agent),
    );
    found.extend(rows.iter().filter_map(recording));
    if machine::offered(home) {
        if offline || machine::allowed(home) {
            found.extend(rows.iter().filter_map(notices));
        } else {
            found.push(
                off(
                    "messages",
                    "this machine cannot read your chats",
                    "chats_not_allowed",
                    "neosian chat connect asks you to allow it",
                )
                .shown("This computer cannot read your chats")
                .run("neosian chat connect"),
            );
        }
    }
    if crate::update::mode(home) == "off" {
        found.push(off(
            "updates",
            "neosian does not look for a newer version by itself",
            "updates_off",
            "neosian update looks once; neosian update --mode auto keeps neosian up to date, and --mode notify only tells you",
        )
        .shown("neosian does not look for new versions")
        .run("neosian update --mode auto"));
    }
    found
}

fn agent(row: &Value) -> Check {
    let client = row["client"].as_str().unwrap_or_default();
    off(
        "agents",
        format!("{} was left unticked in setup", label(row)),
        "agent_unticked",
        format!("neosian setup --client {client} --write connects it"),
    )
    .shown(format!("{} was left out in setup", label(row)))
    .run(format!("neosian setup --client {client} --write"))
}

fn label(row: &Value) -> &str {
    row["label"].as_str().unwrap_or_default()
}

fn recording(row: &Value) -> Option<Check> {
    let storage = &row["registrations"]["hooks"]["storage"];
    (row["hooks_present"] == true && storage["capture"] == "off").then(|| {
        let profile = storage["profile"]["profile"].as_str().unwrap_or("-");
        off(
            "recording",
            format!(
                "{} records no conversations (profile {profile})",
                label(row)
            ),
            "capture_off",
            "neosian docs profiles, under History and capture, says how to turn it on",
        )
        .shown(format!("{} records no conversations", label(row)))
    })
}

fn notices(row: &Value) -> Option<Check> {
    let told = row["chat"].is_null() || row["chat"]["enabled"] == true;
    (row["mcp_registered"] == true && !told).then(|| {
        let client = row["client"].as_str().unwrap_or_default();
        let own = if client == "claude-code" {
            ", except in sessions started with --plugin-dir"
        } else {
            ""
        };
        off(
            "messages",
            format!("{} is not told of chat messages{own}", label(row)),
            "notices_off",
            format!("neosian setup --client {client} --chat on --write turns it on"),
        )
        .run(format!("neosian setup --client {client} --chat on --write"))
    })
}
