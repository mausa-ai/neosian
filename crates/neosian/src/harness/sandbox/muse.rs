//! A Muse Code child's state (X6b), from 1.4.25's nested runs
//! (record/investigation-2026-11-29, section 1E): with only `sessions` of
//! its data directory and a writable `TMPDIR`, fresh and continued turns
//! completed; every other write (its tracing, runtime registry, session
//! index, model catalog, the configuration's auth lock) fails soft. Muse
//! keeps a session at `<data>/sessions/YYYY/MM/DD/<id>/`, and neosian names
//! the ID, so a child may write that one session's directory at whatever
//! date it lies and make the date directories on the way, and nothing of
//! another session. Its private configuration home stays read-only to it.

use std::ffi::OsString;
use std::path::Path;

use super::super::adapter::Agent;
use super::super::text::say;
use super::policy::{Rule, escape, text};
use super::state;

const YEAR: &str = "[0-9][0-9][0-9][0-9]";
const PART: &str = "[0-9][0-9]";

pub fn rules(
    home: &Path,
    var: &dyn Fn(&str) -> Option<OsString>,
    session: Option<&str>,
) -> Result<Vec<Rule>, String> {
    let sessions = state::root(Agent::Muse, home, var)?.join("sessions");
    let shown = text(&sessions)?;
    let session = session
        .filter(|id| uuid::Uuid::parse_str(id).is_ok())
        .ok_or_else(|| say("sandbox_state", &[("agent", "muse"), ("path", &shown)]))?;
    let prefix = escape(&shown);
    let day = format!("{prefix}/{YEAR}/{PART}/{PART}");
    Ok(vec![
        Rule::Literal(shown.clone()),
        Rule::Pattern(format!("^{prefix}/{YEAR}$")),
        Rule::Pattern(format!("^{prefix}/{YEAR}/{PART}$")),
        Rule::Pattern(format!("^{day}$")),
        Rule::Pattern(format!("^{day}/{}(/.*)?$", escape(session))),
    ])
}

/// Muse's configuration directory and its application support folder,
/// for every child's denied roots.
pub fn roots(home: &Path, var: &dyn Fn(&str) -> Option<OsString>) -> Vec<std::path::PathBuf> {
    let xdg = var("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute());
    let config = xdg.unwrap_or_else(|| home.join(".config")).join("muse");
    vec![config, home.join("Library/Application Support/Muse")]
}
