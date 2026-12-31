//! A repository match carries only a normalized remote digest to the selector.
use super::{
    host::{Machine, Result},
    local,
};
use crate::profile::files::Project;
use std::{path::Path, process::Command};

fn key(remote: &str) -> Option<String> {
    let remote = remote.trim();
    if remote.contains(['?', '#', '\\']) || remote.chars().any(char::is_control) {
        return None;
    }
    let (host, path) = if let Some((scheme, rest)) = remote.split_once("://") {
        if !matches!(scheme, "https" | "ssh" | "git" | "http") {
            return None;
        }
        rest.split_once('/')?
    } else {
        let (host, path) = remote.split_once(':')?;
        if host.contains('/') {
            return None;
        }
        (host, path)
    };
    let host = host.rsplit('@').next()?.to_ascii_lowercase();
    let path = path.trim_matches('/').trim_end_matches(".git");
    if host.is_empty() || path.is_empty() {
        return None;
    }
    Some(format!(
        "sha256:{}",
        local::digest(format!("{host}/{path}").as_bytes())
    ))
}

/// The directory's workspace: the one that was named, else the only one that the
/// host assigned to this repository. Nobody is asked: where neither is there, the
/// directory stays as it is.
pub fn select(
    doc: &Machine,
    dir: &Path,
    workspace: Option<&str>,
    bound: impl Fn(&Path) -> bool,
    create: bool,
) -> Result<Option<Project>> {
    if workspace == Some("none") {
        return Ok(None);
    }
    let dir = dir
        .canonicalize()
        .map_err(|_| "cannot resolve project directory")?;
    if !dir.is_dir() {
        return Err("project must be a directory".into());
    }
    let checkout = dir.ancestors().find(|p| p.join(".git").exists());
    let root = checkout.unwrap_or(&dir);
    let Some(name) = workspace.map(str::to_owned).or_else(|| {
        let open = checkout.is_some() && !bound(&dir);
        open.then(|| assigned(doc, root)).flatten()
    }) else {
        return Ok(None);
    };
    if !(doc.profiles.contains_key(&name) || create && name == "new") {
        return Err("workspace is not assigned by this host".into());
    }
    Ok(Some(Project {
        root: root.to_path_buf(),
        profile: name,
    }))
}

/// The workspace that the host assigned to this repository, where it is one.
fn assigned(doc: &Machine, root: &Path) -> Option<String> {
    let key = repository_key(root)?;
    let mut matches = doc.repositories.iter().filter(|r| r.key == key);
    let first = matches.next()?;
    let one = matches.next().is_none() && doc.profiles.contains_key(&first.profile);
    one.then(|| first.profile.clone())
}

fn repository_key(root: &Path) -> Option<String> {
    if !root.join(".git").exists() {
        return None;
    }
    let git = Command::new("git")
        .args(["config", "--local", "--get", "remote.origin.url"])
        .current_dir(root)
        .output()
        .ok()
        .filter(|p| p.status.success())?;
    key(std::str::from_utf8(&git.stdout).ok()?)
}

pub fn create(agent: &ureq::Agent, url: &str, bearer: &str, root: &Path) -> Result<String> {
    let name = root
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| super::host::display(s, 128))
        .ok_or("project requires a workspace name")?;
    let payload = serde_json::json!({"name":name,"repository_key":repository_key(root)});
    let mut response = agent
        .post(url)
        .header("Authorization", format!("Bearer {bearer}"))
        .send_json(&payload)
        .map_err(super::host::transport)?;
    super::host::status(&response, &[200, 201])?;
    #[derive(serde::Deserialize)]
    struct Created {
        profile: String,
    }
    let created: Created = super::host::body(&mut response)?;
    crate::profile::validate::name(&created.profile)?;
    Ok(created.profile)
}
