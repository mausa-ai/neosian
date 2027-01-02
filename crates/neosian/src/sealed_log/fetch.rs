//! `neosian sealed-fetch --home H`, a hidden verb: has everything that the sealed logs hold
//! on this computer (DESIGN §40.60). A login starts it, and so does a command that would
//! have to wait too long for a history. It runs detached and only once at a time.

use std::io;
use std::path::{Path, PathBuf, absolute};
use std::process::{Command, Stdio};

use clap::Args;

use super::store::SealedStore;
use crate::login::local::{self, MachineCredential, State};
use crate::profile::files;
use crate::record::landing::spawn::detach;
use crate::store::error::{Error, MemoryError};

/// Fetch what this machine does not have yet of the memory and history with full encryption.
#[derive(Args)]
pub struct Fetch {
    /// The neosian home it is for.
    #[arg(long)]
    home: PathBuf,
}

/// The credential of a login, as one of its own profiles has it.
fn credential(home: &Path, login: &State) -> Result<MachineCredential, String> {
    let profile = login.managed.first().ok_or("this login has no profile")?;
    Ok(MachineCredential {
        home: home.into(),
        host: login.host.clone(),
        account: login.account.id.clone(),
        state_url: login.state_url.clone(),
        profile: profile.clone(),
        workspace: files::read(home, profile)?.workspace_id,
    })
}

fn fetch(home: &Path) -> Result<(), Error> {
    let wrong = |why: String| Error::from(MemoryError::configuration(why));
    let login = local::state(home).map_err(wrong)?;
    let Some(login) = login.filter(|one| !one.signed_out && one.logs_endpoint.is_some()) else {
        return Ok(());
    };
    let credential = credential(home, &login).map_err(wrong)?;
    Ok(SealedStore::of_login(&login, credential)?.fetch()?)
}

/// Nobody reads what it says: the command that needs the history says what is missing.
pub fn run(args: &Fetch) -> u8 {
    u8::from(fetch(&args.home).is_err())
}

/// Start it, detached. Where it cannot start, every reading goes on a little by itself.
pub fn spawn(home: &Path) {
    let start = || -> io::Result<()> {
        let home = absolute(home)?;
        let mut command = Command::new(crate::program::path()?);
        command.args(["sealed-fetch", "--home"]).arg(&home);
        command.current_dir(&home).stdin(Stdio::null());
        command.stdout(Stdio::null()).stderr(Stdio::null());
        detach(&mut command);
        command.spawn().map(drop)
    };
    let _ = start();
}
