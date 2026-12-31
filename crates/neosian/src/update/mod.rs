//! Binary updates use published GitHub Releases that carry our own signature (§39.5).

mod alone;
mod apply;
mod aside;
mod check;
#[cfg(test)]
mod command_tests;
mod fetch;
mod handover;
#[cfg(test)]
mod handover_tests;
mod plan;
mod receipt;
mod shown;
mod signed;
#[cfg(test)]
mod tests;
mod version;

use crate::{clients::context::Context, config, home, shape, store::time::Stamp};
pub use alone::{along, busy, tell};
use apply::{install, releases};
use check::{latest, newest, stamp};
use clap::Args;
use fetch::Source;
use handover::Stream;
use plan::plan;
use serde_json::{Value, json};
pub use shown::{standing, version};
use std::{
    io::{self, Write},
    path::Path,
};

const MODES: [&str; 3] = ["off", "notify", "auto"];

#[derive(Args)]
pub struct Update {
    /// Check and print without installing the update.
    #[arg(long)]
    check: bool,
    /// Install an available update and refresh existing registrations (the default).
    #[arg(long, conflicts_with = "check")]
    write: bool,
    #[arg(long)]
    json: bool,
    /// Install the next major version too; read what it changes first.
    #[arg(long, conflicts_with = "check")]
    major: bool,
    /// auto: neosian keeps itself up to date. notify: it says once when there is
    /// a new release. off: it looks for none by itself.
    #[arg(long, value_parser = MODES)]
    mode: Option<String>,
    /// The process that updates by itself; every command may start it.
    #[arg(long, hide = true)]
    alone: bool,
}

pub fn mode(root: &Path) -> String {
    chosen(root).unwrap_or("off".into())
}

/// None until somebody chose.
pub fn chosen(root: &Path) -> Option<String> {
    config::read(&root.join("config.toml"))
        .ok()
        .and_then(|doc| doc.get("update")?.get("mode")?.as_str().map(str::to_string))
        .filter(|m| MODES.contains(&m.as_str()))
}

pub fn run(args: &Update, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    if args.alone {
        return alone::run(args);
    }
    match execute(args, out, err) {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            if args.json {
                writeln!(out, "{}", json!({"error": error.to_string(), "hint": null}))?;
            }
            writeln!(err, "error: {error}")?;
            Ok(1)
        }
        result => result,
    }
}

/// Whether this installation is one that neosian can replace.
pub fn possible() -> bool {
    Context::new().is_ok_and(|context| receipt::owned(&context, crate::version::VERSION).is_ok())
}

/// Keeps what the person chose.
pub fn choose(root: &Path, mode: &str) -> io::Result<()> {
    let path = root.join("config.toml");
    let mut doc = config::read(&path)?;
    let section = doc
        .entry("update")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !section.is_table() {
        *section = toml::Value::Table(toml::Table::new());
    }
    if let Some(section) = section.as_table_mut() {
        section.insert("mode".into(), toml::Value::String(mode.into()));
    }
    config::write(&path, &doc)
}

fn execute(args: &Update, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let root = home::home()?;
    if let Some(mode) = &args.mode {
        choose(&root, mode)?;
        if args.json {
            writeln!(out, "{}", json!({"mode": mode}))?;
        } else {
            writeln!(out, "update mode {mode}")?;
        }
        return Ok(0);
    }
    let context = Context::new()?;
    let mode = mode(&root);
    let latest = latest(&newest());
    if let Some(latest) = &latest {
        stamp(&root, latest, Stamp::now())?;
    }
    let source = releases(&root);
    complete(args, &context, latest.as_ref(), &mode, &source, out, err)
}

fn complete(
    args: &Update,
    context: &Context,
    latest: Option<&version::Version>,
    mode: &str,
    source: &Source,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<u8> {
    // An explicit update is already consent to install. The saved policy only
    // controls passive checks at the human status door, not this command.
    let decision = plan(
        crate::version::VERSION,
        latest,
        context,
        !args.check,
        args.major,
    );
    if !args.json {
        let mut view = crate::look::page(&mut *out);
        if view.rich() {
            return shown::update(args, &decision, context, source, &mut view);
        }
    }
    if !args.json {
        writeln!(out, "{}", decision.line)?;
        out.flush()?;
    }
    let mut code = u8::from(matches!(decision.action, "refuse" | "unreachable"));
    let mut refresh = Value::Null;
    if decision.action == "apply" {
        code = match install(&decision, context, source, &mut |_| ()) {
            Ok(true) => 0,
            Ok(false) => {
                writeln!(err, "error: {}", unfit(&decision))?;
                1
            }
            Err(error) => {
                writeln!(err, "error: {error}")?;
                1
            }
        };
    }
    if !args.check && code == 0 && matches!(decision.action, "apply" | "current") {
        (code, refresh) = handover::refresh(
            &context.executable,
            args.json,
            &mut |stream, bytes| match stream {
                Stream::Out => out.write_all(bytes).and_then(|()| out.flush()),
                Stream::Err => err.write_all(bytes),
            },
        )?;
        if decision.action == "apply" && !args.json {
            writeln!(out, "{}", installed(&decision))?;
        }
    }
    if args.json {
        writeln!(
            out,
            "{}",
            json!({"current": crate::version::VERSION, "latest": decision.latest.as_ref().map(ToString::to_string), "shape": shape::kind(&context.env), "mode": mode, "action": decision.action, "line": decision.line, "refresh": refresh})
        )?;
    }
    Ok(code)
}

fn unfit(decision: &plan::Decision) -> String {
    let (latest, current) = (decision.latest.as_ref(), &decision.current);
    let latest = latest.map(ToString::to_string).unwrap_or_default();
    format!("neosian {latest} does not start here; you still have {current}")
}

/// Running clients keep the previous release in memory until they restart.
fn installed(decision: &plan::Decision) -> String {
    let latest = decision.latest.as_ref();
    format!(
        "neosian {} is installed; restart running clients so they use it.",
        latest.map(ToString::to_string).unwrap_or_default()
    )
}
