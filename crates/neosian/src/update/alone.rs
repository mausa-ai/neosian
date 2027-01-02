//! neosian keeps itself up to date where its person said so. Any command looks
//! whether a day is over and, if so, starts a process of its own for the rest:
//! nothing waits for it, and nothing is said until it is through. It takes a
//! release a day after it was signed and once the agents here are quiet, and says
//! so in one line under the next command that a person runs.

use super::{Update, apply, check, fetch::Source, handover, plan::plan, version::Version};
use crate::{
    clients::context::Context,
    home,
    record::landing::spawn::detach,
    store::{fileio, time::Stamp},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};

const DAY: Duration = Duration::from_secs(86_400);
/// Agents are quiet when none has used neosian for this long.
const QUIET: Duration = Duration::from_secs(180);
/// Then it is left for the next day.
const PATIENCE: Duration = Duration::from_secs(12 * 3600);
/// Only one process at a time looks or waits.
const LOCK: &str = "update-alone.lock";
/// How old this file is says when the last look was.
const LOOK: &str = "update-look";
/// It is there while an update waits, and its age says when an agent was last busy.
const BUSY: &str = "update-busy";
const STATE: &str = "update.json";

/// What the next command that a person runs may have to say.
#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct State {
    /// The newest release that waits for its person, and why it does.
    waits: Option<(String, String)>,
    /// The release that `waits` was last said about.
    said: Option<String>,
    /// Installed since the last word: from which one to which.
    done: Option<(String, String)>,
    /// It did not start here, so it is not tried again.
    failed: Option<String>,
    /// How many days in a row something else was in the way.
    troubles: u8,
    /// Whether the person was told that neosian can do this.
    offered: bool,
}

const OFFER: &str =
    "neosian can keep itself up to date. To turn that on, run: neosian update --mode auto";

impl State {
    fn of(root: &Path) -> Self {
        let text = fs::read_to_string(root.join(STATE)).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    fn keep(&self, root: &Path) -> io::Result<()> {
        let text = serde_json::to_string(self).map_err(io::Error::other)?;
        fileio::atomic_write(&root.join(STATE), &text, false)
    }

    /// The line for the person, once.
    fn line(&mut self) -> Option<String> {
        if let Some((from, to)) = self.done.take() {
            return Some(format!(
                "neosian updated itself from {from} to {to}. Agents that are open use it once they start again."
            ));
        }
        let (version, words) = self.waits.as_ref()?;
        if self.said.as_ref() == Some(version) {
            return None;
        }
        self.said = Some(version.clone());
        Some(words.clone())
    }

    /// Once, for a computer whose person was never asked: at `neosian login` the
    /// page asks.
    fn offer(&mut self, chosen: bool, possible: impl FnOnce() -> bool) -> Option<String> {
        if chosen || self.offered || !possible() {
            return None;
        }
        self.offered = true;
        Some(OFFER.into())
    }
}

fn age(file: &Path) -> Option<Duration> {
    let changed = fs::metadata(file).and_then(|found| found.modified()).ok()?;
    // A clock that was set back must not hold everything up.
    Some(SystemTime::now().duration_since(changed).unwrap_or(DAY))
}

fn touch(file: &Path) -> io::Result<()> {
    fileio::private_mkdir(file.parent().unwrap_or(file))?;
    File::create(file)?.set_modified(SystemTime::now())
}

/// An agent uses neosian now, so an update waits. Nothing where none does.
pub fn busy(root: &Path) {
    if let Ok(busy) = File::options().write(true).open(root.join(BUSY)) {
        let _ = busy.set_modified(SystemTime::now());
    }
}

/// With every command: says that somebody is at work, and starts the day's look.
pub fn along(verb: &str) {
    if matches!(
        verb,
        "update" | "login" | "logout" | "record-land" | "sealed-fetch"
    ) {
        return;
    }
    let Ok(root) = home::home() else { return };
    busy(&root);
    // An update asks the next program for its version before it lets it in.
    if verb == "version" {
        return;
    }
    let look = root.join(LOOK);
    if age(&look).is_some_and(|age| age < DAY) || super::mode(&root) == "off" {
        return;
    }
    // First, so that of several commands at once only one goes on.
    if touch(&look).is_ok()
        && let Ok(program) = crate::program::path()
    {
        let mut command = Command::new(program);
        command
            .args(["update", "--alone"])
            .current_dir(&root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        detach(&mut command);
        let _ = command.spawn();
    }
}

/// Under a command that a person ran in a terminal.
pub fn tell(err: &mut impl Write) -> io::Result<()> {
    let root = home::home()?;
    let mut state = State::of(&root);
    let line = state
        .line()
        .or_else(|| state.offer(super::chosen(&root).is_some(), super::possible));
    if let Some(line) = line {
        // Said again and again it would only disturb: not said where it cannot be kept.
        state.keep(&root)?;
        writeln!(err, "\n{line}")?;
    }
    Ok(())
}

/// The process of its own.
pub fn run(args: &Update) -> io::Result<u8> {
    let root = home::home()?;
    // Several commands at once may each have started one.
    let Some(_alone) = apply::turn(&root.join(LOCK))? else {
        return Ok(0);
    };
    let context = Context::new()?;
    let source = apply::releases(&root);
    let latest = check::latest(&check::newest());
    let Some(latest) = latest else {
        // No connection: an hour from now it may be there.
        let look = File::options().write(true).open(root.join(LOOK))?;
        look.set_modified(SystemTime::now() - DAY + Duration::from_secs(3600))?;
        return Ok(0);
    };
    check::stamp(&root, &latest, Stamp::now())?;
    let auto = super::mode(&root) == "auto";
    // It may have waited for hours, and its person may have changed their mind.
    let ready =
        || quiet(&root, QUIET, PATIENCE, Duration::from_secs(5)) && super::mode(&root) == "auto";
    let result = go(&root, &context, &source, &latest, auto, args.major, ready);
    let _ = fs::remove_file(root.join(BUSY));
    result
}

fn go(
    root: &Path,
    context: &Context,
    source: &Source,
    latest: &Version,
    auto: bool,
    major: bool,
    ready: impl FnOnce() -> bool,
) -> io::Result<u8> {
    let current = crate::version::VERSION;
    let mut state = State::of(root);
    let decision = plan(current, Some(latest), context, auto, major);
    match decision.action {
        "current" => return Ok(0),
        "apply" => {}
        _ => {
            state.waits = Some((latest.to_string(), decision.line));
            state.keep(root)?;
            return Ok(0);
        }
    }
    if state.failed.as_deref() == Some(&latest.to_string()) {
        return Ok(0);
    }
    // Not signed yet, or signed today: tomorrow is another day.
    let signed = source.signed(latest)?;
    if Stamp::now().instant() - signed.at.instant() < DAY.as_micros() as i64 || !ready() {
        return Ok(0);
    }
    let result = apply::install(&decision, context, source, &mut |_| ());
    state = State::of(root);
    let words = match &result {
        Ok(true) => {
            state.done = Some((current.into(), latest.to_string()));
            (state.waits, state.troubles) = (None, 0);
            // What it could not refresh, `neosian doctor` says.
            handover::refresh(&context.executable, true, &mut |_, _| Ok(()))?;
            None
        }
        Ok(false) => {
            state.failed = Some(latest.to_string());
            Some(super::unfit(&decision))
        }
        // Perhaps only today, so it is said after the third day.
        Err(error) => {
            state.troubles = state.troubles.saturating_add(1);
            (state.troubles == 3).then(|| {
                format!("neosian {latest} could not be installed here: {error}. Try it with: neosian update")
            })
        }
    };
    if let Some(words) = words {
        state.waits = Some((latest.to_string(), words));
        state.said = None;
    }
    state.keep(root)?;
    Ok(u8::from(!matches!(result, Ok(true))))
}

/// Waits until no agent has used neosian for `quiet`, or gives up after `patience`.
fn quiet(root: &Path, quiet: Duration, patience: Duration, step: Duration) -> bool {
    let busy = root.join(BUSY);
    let begun = SystemTime::now();
    if touch(&busy).is_err() {
        return false;
    }
    loop {
        std::thread::sleep(step);
        match age(&busy) {
            Some(age) if age >= quiet => return true,
            Some(_) if begun.elapsed().is_ok_and(|since| since < patience) => {}
            _ => return false,
        }
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::super::tests::{Published, installation};
    use super::*;
    use crate::testing::Scratch;
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt;

    fn newer() -> String {
        let (base, patch) = crate::version::VERSION.rsplit_once('.').unwrap();
        format!("{base}.{}", patch.parse::<u64>().unwrap() + 1)
    }

    fn here(scratch: &Scratch) -> Context {
        let (context, mut receipt) = installation(scratch);
        receipt["version"] = json!(crate::version::VERSION);
        scratch.plant("neosian-receipt.json", &receipt.to_string());
        let now = format!("#!/bin/sh\necho 'neosian v{}'\n", crate::version::VERSION);
        scratch.plant("install dir/neosian", &now);
        fs::set_permissions(&context.executable, fs::Permissions::from_mode(0o700)).unwrap();
        context
    }

    /// One day's process with this release, and what the person hears after it.
    fn day(scratch: &Scratch, published: &Published, auto: bool, ready: bool) -> Option<String> {
        let latest = Version::parse(&newer()).unwrap();
        let context = here(scratch);
        let _ = published.give(scratch, |source| {
            go(
                scratch.path(),
                &context,
                source,
                &latest,
                auto,
                false,
                || ready,
            )
        });
        let mut state = State::of(scratch.path());
        let line = state.line();
        state.keep(scratch.path()).unwrap();
        line
    }

    fn program(works: bool) -> String {
        let version = if works { newer() } else { "0.0.0".into() };
        format!(
            "#!/bin/sh\n[ \"$1\" = setup ] && echo '{{\"success\":true}}' && exit\necho 'neosian v{version}'\n"
        )
    }

    fn installed(scratch: &Scratch) -> bool {
        let program = scratch.path().join("install dir/neosian");
        fs::read_to_string(program).unwrap().contains(&newer())
    }

    #[test]
    fn a_release_is_taken_a_day_after_it_was_signed_and_once_all_is_quiet() {
        let scratch = Scratch::new("update-alone");
        let old = Published::new(&newer(), &program(true));
        assert_eq!(day(&scratch, &old, true, false), None);
        assert!(!installed(&scratch), "an agent works");
        let today = Published::new(&newer(), &program(true));
        let today = today.signed_at(&newer(), &Stamp::now().z());
        assert_eq!(day(&scratch, &today, true, true), None);
        assert!(!installed(&scratch), "it is from today");
        let line = day(&scratch, &old, true, true).unwrap();
        assert!(installed(&scratch));
        let words = format!("from {} to {}", crate::version::VERSION, newer());
        assert!(line.contains(&words), "{line}");
        assert_eq!(State::of(scratch.path()).line(), None, "it is said once");
    }

    #[test]
    fn one_that_does_not_start_is_not_tried_again() {
        let scratch = Scratch::new("update-alone-fails");
        let broken = Published::new(&newer(), &program(false));
        let line = day(&scratch, &broken, true, true).unwrap();
        assert!(
            line.contains("you still have") && !installed(&scratch),
            "{line}"
        );
        let works = Published::new(&newer(), &program(true));
        assert_eq!(day(&scratch, &works, true, true), None);
        assert!(!installed(&scratch));
    }

    #[test]
    fn what_was_only_in_the_way_is_tried_again_and_told_after_three_days() {
        let scratch = Scratch::new("update-alone-trouble");
        let good = Published::new(&newer(), &program(true));
        let turn = apply::turn(&scratch.path().join("update.lock")).unwrap();
        assert_eq!(day(&scratch, &good, true, true), None);
        assert_eq!(day(&scratch, &good, true, true), None);
        let line = day(&scratch, &good, true, true).unwrap();
        assert!(line.contains("another update"), "{line}");
        drop(turn);
        let line = day(&scratch, &good, true, true).unwrap();
        assert!(line.contains("updated itself") && installed(&scratch));
        assert_eq!(State::of(scratch.path()).troubles, 0);
    }

    #[test]
    fn who_said_no_hears_of_each_release_once() {
        let scratch = Scratch::new("update-alone-no");
        let published = Published::new(&newer(), &program(true));
        let line = day(&scratch, &published, false, true).unwrap();
        assert!(line.ends_with("neosian update"), "{line}");
        assert_eq!(day(&scratch, &published, false, true), None);
        assert!(!installed(&scratch));
    }

    #[test]
    fn it_waits_for_agents_and_not_for_ever() {
        let scratch = Scratch::new("update-quiet");
        let ms = Duration::from_millis;
        assert!(quiet(scratch.path(), ms(20), DAY, ms(5)));
        assert!(!quiet(scratch.path(), DAY, ms(20), ms(5)));
        // Whoever takes the file away calls it off.
        let busy = scratch.path().join(BUSY);
        std::thread::scope(|scope| {
            let waits = scope.spawn(|| quiet(scratch.path(), DAY, DAY, ms(5)));
            while !busy.exists() {
                std::thread::sleep(ms(1));
            }
            std::thread::sleep(ms(20));
            fs::remove_file(&busy).unwrap();
            assert!(!waits.join().unwrap());
        });
    }

    #[test]
    fn it_is_offered_once_and_only_where_nobody_chose() {
        let mut state = State::default();
        assert_eq!(state.offer(true, || true), None);
        assert_eq!(state.offer(false, || false), None);
        assert_eq!(state.offer(false, || true).as_deref(), Some(OFFER));
        assert_eq!(state.offer(false, || true), None);
    }
}
