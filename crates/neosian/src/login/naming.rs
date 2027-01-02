//! What a project is called on this computer, for an account with full encryption. Its host
//! knows no names (DESIGN §40.60): they are in the index, for whoever has the person's keys.
//! A project that is here already keeps the name that it has here.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::host::{Machine, Result};
use super::local::State;
use crate::profile::files;
use crate::profile::model::Profile;
use crate::sealed_log::fetch;
use crate::sealed_log::index::Book;
use crate::sealed_log::names::Told;
use crate::sealed_log::wire::folder;

const PERSONAL: &str = "personal";
/// What a command understands as something else.
const TAKEN: [&str; 3] = [PERSONAL, "new", "none"];
const LONGEST: usize = 64;

/// By the names of the host, those of this computer. A project that the index does not
/// have, or that cannot be read yet, is not in it.
pub type Called = BTreeMap<String, String>;

fn scope(workspace: &str) -> String {
    format!("workspace:{workspace}")
}

/// The projects that this login has here, as the IDs of their workspaces and their names.
fn here(home: &Path, login: Option<&State>) -> Vec<(String, String)> {
    let managed = login.into_iter().flat_map(|login| &login.managed);
    let known = managed.filter_map(|name| {
        let profile = files::read(home, name).ok()?;
        Some((profile.workspace_id, name.clone()))
    });
    known.collect()
}

/// What a command and a folder can have as a name.
fn plain(name: &str) -> String {
    let mut out = String::new();
    for letter in name.to_ascii_lowercase().chars() {
        if letter.is_ascii_alphanumeric() || "_-".contains(letter) {
            out.push(letter);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches(['-', '_']);
    match out.chars().next() {
        None => "workspace".into(),
        Some(first) if first.is_ascii_alphabetic() => out.into(),
        Some(_) => format!("workspace-{out}"),
    }
}

/// `name`, or the same with a number where that is taken. Then it is taken, too.
fn free(name: &str, taken: &mut BTreeSet<String>) -> String {
    let cut = |length: usize| &name[..name.len().min(length)];
    let mut found = cut(LONGEST).to_owned();
    let mut number = 1;
    while !taken.insert(found.clone()) {
        number += 1;
        let end = format!("-{number}");
        found = format!("{}{end}", cut(LONGEST - end.len()));
    }
    found
}

/// The login that is here, for the logs that the host has now.
fn reader(login: Option<&State>, doc: &Machine) -> Option<State> {
    login.map(|login| State {
        logs_endpoint: doc.logs_endpoint.clone(),
        ..login.clone()
    })
}

/// How the host of `doc` may hear of projects, asked in the index if it is not known here.
pub fn told(home: &Path, login: Option<&State>, doc: &Machine) -> Told {
    let of = || Told::of(home, &doc.account.id, doc.logs_endpoint.is_some());
    let known = of();
    if matches!(known, Told::NotAtAll)
        && let Some(login) = reader(login, doc)
        && fetch::index(home, &login).is_ok()
    {
        return of();
    }
    known
}

/// The names that no new project can have here. A person may have profiles of their own,
/// which no host knows, also without any binding.
fn taken(home: &Path) -> BTreeSet<String> {
    let own = files::registry(home).unwrap_or_default();
    let bound = own.projects.into_iter().map(|one| one.profile);
    let there = std::fs::read_dir(home.join("profiles"));
    let there = there.into_iter().flatten().flatten().filter_map(|file| {
        let name = file.file_name().into_string().ok()?;
        Some(name.strip_suffix(".toml")?.to_owned())
    });
    let words = TAKEN.iter().map(|one| (*one).to_owned());
    let known = words.chain(own.profiles.into_keys()).chain(bound);
    known.chain(there).collect()
}

/// The names that the projects of `doc` have here.
fn called(home: &Path, login: Option<&State>, doc: &Machine) -> Called {
    let here: Called = here(home, login).into_iter().collect();
    let mut called = Called::new();
    for (alias, profile) in &doc.profiles {
        let known = here.get(&profile.workspace_id).map(String::as_str);
        let known = if alias == PERSONAL {
            Some(PERSONAL)
        } else {
            known
        };
        called.extend(known.map(|name| (alias.clone(), name.to_owned())));
    }
    let new = doc
        .profiles
        .iter()
        .filter(|one| !called.contains_key(one.0));
    let new: Vec<_> = new.map(|(a, p)| (a, scope(&p.workspace_id))).collect();
    if new.is_empty() {
        return called;
    }
    let mut book = Book::open(&folder(home, &doc.account.id)).unwrap_or_default();
    if new.iter().any(|(_, scope)| !book.projects.contains_key(scope))
        // Without the keys, or without a line, they wait for the next time.
        && let Some(now) = reader(login, doc).and_then(|login| fetch::index(home, &login).ok())
    {
        book = now;
    }
    let mut taken = taken(home);
    for (alias, scope) in new {
        if let Some(project) = book.projects.get(&scope) {
            // An older neosian wrote no names.
            let name = Some(&project.name).filter(|name| !name.is_empty());
            let name = free(&plain(name.unwrap_or(alias)), &mut taken);
            called.insert(alias.clone(), name);
        }
    }
    called
}

/// The same for an account whose projects the host knows. Its names are the ones here, but
/// for what this computer called something else while the host did not know them: a folder
/// that is bound to a name must never find another project under it.
fn kept(home: &Path, login: Option<&State>, doc: &Machine) -> Called {
    let here = here(home, login);
    let mut taken: BTreeSet<String> = here.iter().map(|(_, name)| name.clone()).collect();
    let name = |(alias, profile): (&String, &Profile)| {
        let id = &profile.workspace_id;
        let assigned = doc.profiles.values().filter(|one| one.workspace_id == *id);
        let known: Vec<_> = here.iter().filter(|(one, _)| one == id).collect();
        let name = match (assigned.count(), &known[..]) {
            (1, [(_, name)]) => name.clone(),
            (1, []) => free(alias, &mut taken),
            // Where a project has several names, they are all the host's.
            _ => alias.clone(),
        };
        (alias.clone(), name)
    };
    doc.profiles.iter().map(name).collect()
}

/// Put the names of this computer into what the host assigned.
pub fn name(home: &Path, login: Option<&State>, doc: &mut Machine) -> Called {
    let is_sealed = doc.logs_endpoint.is_some();
    let called = if is_sealed {
        // Chats name projects with the key that this reads, if it is not here yet.
        told(home, login, doc);
        called(home, login, doc)
    } else {
        kept(home, login, doc)
    };
    if !is_sealed && called.iter().all(|(alias, name)| alias == name) {
        return called;
    }
    let scopes = doc.profiles.iter().filter_map(|(alias, profile)| {
        let name = called.get(alias)?;
        Some((scope(&profile.workspace_id), name.clone()))
    });
    let scopes: Called = scopes.collect();
    for (alias, mut profile) in std::mem::take(&mut doc.profiles) {
        let Some(name) = called.get(&alias) else {
            continue;
        };
        let own = scope(&profile.workspace_id);
        let mut paths = BTreeSet::from(["me".to_owned(), "project".to_owned()]);
        profile.mounts.retain_mut(|mount| {
            if mount.scope == own || !mount.scope.starts_with("workspace:") {
                return true;
            }
            let Some(other) = scopes.get(&mount.scope) else {
                // What nobody here can name yet waits. A host that knows names said this one.
                mount.path = free(&mount.path, &mut paths);
                return !is_sealed;
            };
            let is_taken = ["me", "project"].contains(&other.as_str());
            let path = if is_taken {
                format!("ws-{other}")
            } else {
                other.clone()
            };
            mount.path = free(&path, &mut paths);
            true
        });
        if is_sealed {
            profile.name.clone_from(name);
        }
        doc.profiles.insert(name.clone(), profile);
    }
    doc.repositories
        .retain_mut(|one| match called.get(&one.profile) {
            Some(name) => {
                one.profile.clone_from(name);
                true
            }
            None => false,
        });
    called
}

/// A project that the host just made, by the host's name, and what to call it.
pub struct Made {
    pub alias: String,
    pub name: String,
    /// The plain fingerprint of its repository.
    pub repository: Option<String>,
}

/// As `name` does it, after the new project got its own in the index. The answer is what
/// it is called here.
pub fn with_new(
    home: &Path,
    login: Option<&State>,
    doc: &mut Machine,
    made: &Made,
) -> Result<String> {
    let missing = "new workspace is not assigned to the authenticated account";
    let profile = doc.profiles.get(&made.alias).ok_or(missing)?;
    if doc.logs_endpoint.is_some() {
        let login = reader(login, doc).ok_or(missing)?;
        let scope = scope(&profile.workspace_id);
        fetch::introduce(home, &login, &scope, &made.name, made.repository.as_deref())?;
    }
    let called = name(home, login, doc);
    Ok(called.get(&made.alias).ok_or(missing)?.clone())
}

#[cfg(test)]
#[path = "naming_tests.rs"]
mod tests;
