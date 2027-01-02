//! Puts a signed release in the place of this one. It is unpacked and started once
//! before that, so one that does not run here never gets there.

use super::{
    aside,
    fetch::{self, Source},
    plan::Decision,
    receipt, signed,
    version::Version,
};
use crate::{
    clients::context::Context,
    store::fileio::{private, private_mkdir},
};
use std::{
    fs::{File, TryLockError},
    io,
    path::Path,
    process::Command,
    thread,
    time::Duration,
};

/// How far an update is, for the person who watches it.
pub enum Step<'a> {
    /// So many bytes came, and they are the ones that were signed.
    Checked(usize, &'a signed::Signed),
}

/// The releases on GitHub and the keys whose signature counts.
pub fn releases(root: &Path) -> Source<'static> {
    Source {
        get: &fetch::load,
        keys: signed::KEYS,
        folder: root.join("update"),
    }
}

/// Held by one process at a time. It is free again once that one ends, however it
/// does. One that is just ending is waited for: a program it started may hold on to
/// it for a moment longer.
pub fn turn(file: &Path) -> io::Result<Option<File>> {
    private_mkdir(file.parent().unwrap_or(file))?;
    let file = private()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(file)?;
    for _ in 0..20 {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(50)),
            Err(TryLockError::Error(error)) => return Err(error),
        }
    }
    Ok(None)
}

/// Whether the release is installed now: no when it does not start here, and an
/// error when something else was in the way. Then everything is as it was before.
pub fn install(
    decision: &Decision,
    context: &Context,
    source: &Source,
    told: &mut dyn FnMut(Step),
) -> io::Result<bool> {
    let Some(latest) = &decision.latest else {
        return Err(io::Error::other("nothing to install"));
    };
    let Some(_turn) = turn(&source.folder.with_extension("lock"))? else {
        return Err(io::Error::other(
            "another update of neosian is at work; try again in a moment",
        ));
    };
    let result = replace(&decision.current, latest, context, source, told);
    source.clear();
    result
}

fn replace(
    current: &str,
    latest: &Version,
    context: &Context,
    source: &Source,
    told: &mut dyn FnMut(Step),
) -> io::Result<bool> {
    // Again, now that nobody else can change it: whoever was here before may have.
    let owned = receipt::owned(context, current).map_err(io::Error::other)?;
    let signed = source.signed(latest)?;
    let next = source.program(latest, &signed, told)?;
    if !reports(&next, latest) {
        return Ok(false);
    }
    let receipt = owned.announce(latest)?;
    aside::swap(&next, &owned.program)?;
    aside::link(Path::new(&context.executable), &owned.program)?;
    receipt.settle();
    Ok(true)
}

pub fn reports(program: &Path, version: &Version) -> bool {
    let said = Command::new(program).arg("version").output();
    said.is_ok_and(|said| {
        said.status.success()
            && String::from_utf8_lossy(&said.stdout).trim() == format!("neosian v{version}")
    })
}
