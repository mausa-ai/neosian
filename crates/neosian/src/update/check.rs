//! Published binary releases and a separate cache from Python's PyPI check.

use super::{fetch, version::Version};
use crate::store::{fileio, time::Stamp};
use serde_json::Value;
use std::{io, path::Path, time::Duration};

/// Another GitHub than the public one, as the installer names it too. Whatever comes
/// from there has to carry neosian's signature like everything else.
pub fn elsewhere() -> Option<String> {
    let host = std::env::var("NEOSIAN_INSTALLER_GHE_BASE_URL").ok();
    host.filter(|host| !host.is_empty())
}

/// Where the newest release is told.
pub fn newest() -> String {
    let api = elsewhere().map_or("https://api.github.com".into(), |host| {
        format!("{host}/api/v3")
    });
    format!("{api}/repos/mausa-ai/neosian/releases/latest")
}

const STAMP: &str = "binary-update-check";

pub fn latest(url: &str) -> Option<Version> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(2)))
        .max_redirects(0)
        .build()
        .into();
    let value: Value = agent
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", concat!("neosian/", env!("CARGO_PKG_VERSION")))
        .call()
        .ok()?
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_json()
        .ok()?;
    release(&value)
}

pub fn release(value: &Value) -> Option<Version> {
    if value["draft"].as_bool()? || value["prerelease"].as_bool()? {
        return None;
    }
    let tag = value["tag_name"].as_str()?;
    let version = Version::parse(tag.strip_prefix('v')?)?;
    if !version.final_release {
        return None;
    }
    value["assets"]
        .as_array()?
        .iter()
        .any(|a| a["name"] == fetch::ARCHIVE)
        .then_some(version)
}

/// The newest release that was seen, and when somebody last looked.
pub fn last(root: &Path) -> Option<(Stamp, Version)> {
    let text = std::fs::read_to_string(root.join(STAMP)).ok()?;
    let (at, latest) = text.trim().split_once(' ')?;
    Some((Stamp::parse(at).ok()?, Version::parse(latest)?))
}

pub fn stamp(root: &Path, latest: &Version, now: Stamp) -> io::Result<()> {
    fileio::private_mkdir(root)?;
    fileio::atomic_write(&root.join(STAMP), &format!("{} {latest}\n", now.z()), false)
}
