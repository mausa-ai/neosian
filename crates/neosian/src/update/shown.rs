//! `neosian update` and `neosian version` where a terminal can draw.

use super::{
    Update,
    apply::{Step, install},
    check,
    fetch::Source,
    handover::{self, Stream},
    plan::Decision,
};
use crate::{
    clients::context::Context,
    look::{Mark, Panel, Tone, View, page},
    store::time::Stamp,
    version::VERSION,
};
use std::{
    io::{self, Write},
    path::Path,
};

/// A look at the releases counts for this long.
const FRESH: i64 = 3 * 24 * 3600 * 1_000_000;

/// Whether this is the newest release, as the last look had it; nothing when that was
/// long ago.
pub fn standing(root: &Path) -> String {
    let Some((at, latest)) = check::last(root) else {
        return String::new();
    };
    let age = Stamp::now().instant() - at.instant();
    match super::version::Version::parse(VERSION) {
        Some(here) if latest > here => format!("{latest} is out"),
        Some(_) if (0..FRESH).contains(&age) => "up to date".into(),
        _ => String::new(),
    }
}

/// The program, where it is and how it is updated.
pub fn version(out: &mut impl Write) -> io::Result<u8> {
    let mut view = page(&mut *out);
    let root = crate::home::home();
    let (Ok(root), true) = (root, view.rich()) else {
        drop(view);
        return writeln!(out, "{}", crate::version::line()).map(|()| 0);
    };
    view.head(VERSION, &standing(&root))?;
    if let Ok(program) = crate::program::path() {
        view.pair("Program", 8, &program.to_string_lossy())?;
    }
    let mode = match super::chosen(&root).as_deref() {
        Some("auto") => "by themselves",
        Some("notify") => "neosian tells you",
        _ => "only with neosian update",
    };
    view.pair("Updates", 8, mode)?;
    view.gap()?;
    Ok(0)
}

pub fn update(
    args: &Update,
    decision: &Decision,
    context: &Context,
    source: &Source,
    view: &mut View<impl Write>,
) -> io::Result<u8> {
    view.head("update", "")?;
    let latest = decision.latest.as_ref().map(ToString::to_string);
    let latest = latest.unwrap_or_default();
    match decision.action {
        "current" => view.row(Mark::Ok, "neosian", VERSION, "the newest release")?,
        "apply" => {
            view.change(&decision.current, &latest)?;
            let mut news = Vec::new();
            view.under_way("Download", "from GitHub", None)?;
            let result = install(decision, context, source, &mut |step| match step {
                Step::Checked(bytes, signed) => {
                    news.clone_from(&signed.new);
                    let size = format!("{:.1} MB", bytes as f64 / 1e6);
                    let _ = view.row(Mark::Ok, "Downloaded", &size, "");
                    let _ = view.row(Mark::Ok, "Signature", "it is from us", "");
                    let _ = view.under_way("Install", "it is started once first", None);
                }
            });
            match result {
                Ok(true) => view.row(Mark::Ok, "Installed", &latest, "")?,
                Ok(false) => return view.fail(&super::unfit(decision)).map(|()| 1),
                Err(error) => return view.fail(&error.to_string()).map(|()| 1),
            }
            let code = agents(context, view)?;
            if !news.is_empty() {
                let panel = Panel::new(Tone::Quiet, "New");
                view.panel(&news.iter().fold(panel, |panel, line| panel.point(line)))?;
            }
            view.gap()?;
            let again = "Start your agents again when it suits you. Open ones keep working.";
            view.hint(2, again)?;
            view.gap()?;
            return Ok(code);
        }
        "refuse" | "unreachable" => return view.fail(&decision.line).map(|()| 1),
        _ => {
            let title = format!("neosian {latest} is out");
            let panel = Panel::new(Tone::Asks, &title);
            return view.panel(&panel.say(&decision.line)).map(|()| 0);
        }
    }
    let code = if args.check {
        0
    } else {
        agents(context, view)?
    };
    view.gap()?;
    Ok(code)
}

/// The agents' entries are written again by the program that is there now.
fn agents(context: &Context, view: &mut View<impl Write>) -> io::Result<u8> {
    view.under_way("Agents", "their entries are written again", None)?;
    let (mut said, mut notes) = (Vec::new(), Vec::new());
    let (code, _) = handover::refresh(&context.executable, false, &mut |stream, bytes| {
        match stream {
            Stream::Out => said.extend_from_slice(bytes),
            Stream::Err => notes.extend_from_slice(bytes),
        }
        Ok(())
    })?;
    if code == 0 {
        view.row(Mark::Ok, "Agents", "connected", "")?;
    } else {
        view.row(Mark::Warn, "Agents", "not all could be connected again", "")?;
        view.nested().write_all(&said)?;
        view.nested().write_all(&notes)?;
    }
    Ok(code)
}
