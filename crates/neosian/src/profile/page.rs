//! `neosian profile show` for a person; `--json` has every ID and setting.

use super::files::Endpoint;
use super::model::{Access, CaptureMode};
use super::resolve::Resolved;
use crate::look::{Mark, page};
use serde_json::Value;
use std::io::{self, Write};

const NAMES: usize = 10;
/// How many of the projects that can only be read are named.
const NAMED: usize = 8;

pub fn render(profile: &Resolved, out: &mut impl Write) -> io::Result<()> {
    let report = profile.report();
    let mut view = page(out);
    view.step(&profile.name)?;
    view.gap()?;
    view.pair("Workspace", NAMES, &profile.profile.name)?;
    let recording = match profile.profile.capture.mode {
        CaptureMode::Off => "off",
        CaptureMode::Local => "on this computer",
        CaptureMode::Shared => "shared",
    };
    view.pair("Recording", NAMES, recording)?;
    for source in &profile.profile.sources {
        let place = match profile.bindings.get(source).map(|b| &b.endpoint) {
            Some(Endpoint::File { root }) => format!("{source}, in {}", root.display()),
            Some(Endpoint::Http { url, .. }) => format!("{source}, at {url}"),
            Some(Endpoint::Postgres { schema, .. }) => {
                format!("{source}, in Postgres, schema {schema}")
            }
            None => format!("{source}, which is not connected to a place yet"),
        };
        view.pair("Stored", NAMES, &place)?;
    }
    if let Some(issue) = report["issue"].as_str() {
        view.mark(Mark::Fail, issue)?;
    }
    let missing = report["missing_environment"].as_array();
    let missing: Vec<_> = missing
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if !missing.is_empty() {
        let names = missing.join(", ");
        view.mark(Mark::Fail, &format!("It needs these variables: {names}"))?;
    }

    view.step("Memory")?;
    let (own, read): (Vec<_>, Vec<_>) = profile
        .profile
        .mounts
        .iter()
        .partition(|mount| mount.access != Access::Ro);
    let pad = own.iter().map(|mount| mount.path.len() + 1).max();
    for mount in own {
        let access = match mount.access {
            Access::Eo => "to read and edit",
            _ => "to read and write",
        };
        view.pair(&format!("/{}", mount.path), pad.unwrap_or(0), access)?;
    }
    if !read.is_empty() {
        let names: Vec<_> = read.iter().take(NAMED).map(|m| m.path.as_str()).collect();
        let more = match read.len().saturating_sub(NAMED) {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        view.say(&format!("Only to read: {}{more}", names.join(", ")))?;
    }
    view.foot("Every ID and setting: neosian profile show --json")
}
