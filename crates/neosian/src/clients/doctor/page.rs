//! `neosian doctor` for a person: the answer first, then what needs them with the
//! command that repairs it, what works, and what is switched off. `--json` and
//! `--bundle` keep the exact names, codes and summaries.

use super::Check;
use crate::look::{Mark, View, page};
use std::io::{self, Write};

const NAMES: usize = 10;

/// The check's name as a person knows it.
fn name(check: &Check) -> &'static str {
    match check.name {
        "binary" => "neosian",
        "login" => "Sign-in",
        "endpoint" => "Connection",
        "workspace" => "Workspace",
        "agents" => "Agents",
        "spool" => "Recording",
        other => other,
    }
}

/// Every command in a hint, each on its own line; the words around it otherwise.
fn hint<W: Write>(view: &mut View<W>, check: &Check) -> io::Result<()> {
    if !check.run.is_empty() {
        for command in &check.run {
            view.command(6, command)?;
        }
        return Ok(());
    }
    match &check.hint {
        // The sentence already names the copies.
        Some(hint) if check.name != "binary" => view.quiet(6, hint),
        _ => Ok(()),
    }
}

fn answer(wrong: usize) -> String {
    match wrong {
        0 => "Everything works.".into(),
        1 => "One thing needs you.".into(),
        more => format!("{more} things need you."),
    }
}

pub fn render(checks: &[Check], out: &mut impl Write) -> io::Result<()> {
    let with = |status: &str| -> Vec<&Check> {
        let of = checks.iter().filter(|check| check.status == status);
        // What was not tried is said; what this setup does not need is not.
        of.filter(|check| status != "skip" || check.shown.is_some())
            .collect()
    };
    let wrong = [("fail", Mark::Fail), ("warn", Mark::Warn)];
    let right = [("ok", Mark::Ok), ("skip", Mark::Off)];
    let count = with("fail").len() + with("warn").len();
    let mut view = page(out);
    view.head("doctor", crate::version::VERSION)?;
    view.step(&answer(count))?;
    for part in [wrong, right] {
        if part.iter().any(|(status, _)| !with(status).is_empty()) {
            view.gap()?;
        }
        for (status, mark) in part {
            for check in with(status) {
                view.outcome(mark, name(check), NAMES, check.said())?;
                hint(&mut view, check)?;
            }
        }
    }
    if !with("off").is_empty() {
        view.step("Switched off")?;
        for check in with("off") {
            view.say(check.said())?;
            hint(&mut view, check)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_comes_first_and_each_command_stands_alone() {
        let checks = [
            Check::ok("binary", "v1 (binary)").shown("version 1"),
            Check::skip("endpoint", "local"),
            Check::warn("agents", "1/2 ready", "agent_setup_issues", "run setup")
                .shown("Vibe: recording is not connected")
                .run("neosian setup --client vibe --write"),
            Check::fail(
                "spool",
                "1 blocked",
                "recording_blocked",
                "run it\u{1b}[2J again",
            ),
        ];
        let mut out = Vec::new();
        render(&checks, &mut out).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "2 things need you.\n\
             \n\
             \x20 x   Recording   1 blocked\n\
             \x20     run it again\n\
             \x20 !   Agents      Vibe: recording is not connected\n\
             \x20     neosian setup --client vibe --write\n\
             \n\
             \x20 ok  neosian     version 1\n"
        );
    }
}
