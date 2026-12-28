//! `neosian doctor`: end-to-end health checks and content-free support bundles.

mod checks;
mod net;
mod off;
mod page;
#[cfg(test)]
mod tests;

use super::context::{CLIENTS, Context};
use super::status;
use crate::profile::resolve::Resolved;
use crate::{home, shape, version};
use clap::Args;
use serde::Serialize;
use serde_json::json;
use std::io::{self, Write};
use std::path::Path;

#[derive(Args)]
pub struct Doctor {
    /// Inspect this profile instead of the directory's default selection.
    #[arg(long)]
    pub profile: Option<String>,
    /// Override a client's configuration directory (`CLIENT=DIR`).
    #[arg(long, value_name = "CLIENT=DIR")]
    pub at: Vec<String>,
    /// Skip live network reachability checks.
    #[arg(long)]
    pub offline: bool,
    /// Print one JSON object with structured check results.
    #[arg(long)]
    pub json: bool,
    /// Print a content-free diagnostic bundle safe to paste in issue reports.
    #[arg(long)]
    pub bundle: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Check {
    pub name: &'static str,
    pub status: &'static str,
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// The sentence for a person, where it differs from the summary; not in `--json`.
    #[serde(skip)]
    pub shown: Option<String>,
    /// The commands that repair it or switch it on, alone on their lines.
    #[serde(skip)]
    pub run: Vec<String>,
}

impl Check {
    pub(super) fn ok(name: &'static str, summary: impl Into<String>) -> Self {
        Self {
            name,
            status: "ok",
            summary: summary.into(),
            latency_ms: None,
            code: None,
            hint: None,
            shown: None,
            run: vec![],
        }
    }

    pub(super) fn warn(
        name: &'static str,
        summary: impl Into<String>,
        code: &str,
        hint: impl Into<String>,
    ) -> Self {
        Self {
            name,
            status: "warn",
            summary: summary.into(),
            latency_ms: None,
            code: Some(code.into()),
            hint: Some(hint.into()),
            shown: None,
            run: vec![],
        }
    }

    pub(super) fn fail(
        name: &'static str,
        summary: impl Into<String>,
        code: impl Into<String>,
        hint: impl Into<String>,
    ) -> Self {
        Self {
            name,
            status: "fail",
            summary: summary.into(),
            latency_ms: None,
            code: Some(code.into()),
            hint: Some(hint.into()),
            shown: None,
            run: vec![],
        }
    }

    /// What a person reads instead of the summary.
    pub(super) fn shown(mut self, text: impl Into<String>) -> Self {
        self.shown = Some(text.into());
        self
    }

    /// A command that a person can copy.
    pub(super) fn run(mut self, command: impl Into<String>) -> Self {
        self.run.push(command.into());
        self
    }

    pub(super) fn said(&self) -> &str {
        self.shown.as_deref().unwrap_or(&self.summary)
    }

    pub(super) fn skip(name: &'static str, summary: impl Into<String>) -> Self {
        Self {
            name,
            status: "skip",
            summary: summary.into(),
            latency_ms: None,
            code: None,
            hint: None,
            shown: None,
            run: vec![],
        }
    }
}

pub(crate) fn collect(
    args: &Doctor,
    context: &Context,
    home: &Path,
    selected: Option<&Resolved>,
) -> Vec<Check> {
    let rows: Vec<_> = CLIENTS
        .into_iter()
        .map(|client| status::client_status(client, context))
        .filter(|row| row["installed"] == true)
        .collect();
    // An agent the person left out needs no attention; what is off names it.
    let left = super::selection::unticked(home);
    let mut wanted = rows.clone();
    wanted.retain(|row| !super::selection::declined(&left, row));
    let mut checks = vec![
        checks::binary(context),
        checks::login(home),
        net::endpoint(home, selected, args.offline),
        checks::workspace(selected, &context.cwd),
        checks::agents(&wanted, rows.len()),
        checks::spool(home, selected),
    ];
    checks.extend(off::checks(&rows, home, args.offline));
    checks
}

pub(crate) fn render_bundle(
    checks: &[Check],
    shape_kind: &str,
    offline: bool,
    out: &mut impl Write,
) -> io::Result<()> {
    writeln!(out, "--- neosian doctor bundle (content-free) ---")?;
    writeln!(out, "version: {}", version::VERSION)?;
    writeln!(out, "os: {}", std::env::consts::OS)?;
    writeln!(out, "arch: {}", std::env::consts::ARCH)?;
    writeln!(out, "shape: {shape_kind}")?;
    writeln!(out, "offline: {offline}")?;
    writeln!(out, "checks:")?;
    for c in checks {
        let mut meta = Vec::new();
        if let Some(ms) = c.latency_ms {
            meta.push(format!("latency_ms={ms}"));
        }
        if let Some(code) = &c.code {
            meta.push(format!("code={code}"));
        }
        let suffix = if meta.is_empty() {
            String::new()
        } else {
            format!("  [{}]", meta.join(", "))
        };
        writeln!(out, "  [{:<4}] {}: {}{suffix}", c.status, c.name, c.summary)?;
    }
    writeln!(out, "--- end bundle ---")
}

pub fn run(args: &Doctor, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let mut context = Context::new()?;
    if let Err(message) = context.locations(&args.at) {
        return crate::cli::usage(args.json, &message, out, err);
    }
    let root = home::home()?;
    let selected = match crate::profile::resolve::selected(args.profile.as_deref(), &context.cwd) {
        Ok(selected) => selected,
        Err(message) => return crate::cli::usage(args.json, &message, out, err),
    };
    let checks = collect(args, &context, &root, selected.as_ref());
    let ok = !checks.iter().any(|c| c.status == "fail");
    let shape_kind = shape::kind(&context.env);
    if args.json {
        let report = json!({
            "version": version::VERSION,
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "shape": shape_kind,
            "ok": ok,
            "checks": checks,
        });
        writeln!(out, "{report}")?;
    } else if args.bundle {
        render_bundle(&checks, shape_kind, args.offline, out)?;
    } else {
        page::render(&checks, out)?;
    }
    Ok(u8::from(!ok))
}
