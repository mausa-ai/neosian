//! This computer's own switch, beside its credential. The host has one too, and
//! nothing passes unless both are on: turned off here, it is off without a
//! network and whatever the host says.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::login::local::{self, State};

const FILE: &str = "remote.toml";

#[derive(Deserialize, Serialize)]
struct Stored {
    remote_format: u32,
    /// The credential it was turned on for; after another sign-in it is off.
    credential: String,
}

pub fn turn_on(home: &Path, state: &State) -> Result<(), String> {
    let stored = Stored {
        remote_format: 1,
        credential: state.credential_digest.clone(),
    };
    local::write_secret(home, FILE, &stored)
}

pub fn turn_off(home: &Path) -> Result<(), String> {
    local::remove(home, FILE)
}

/// Whether it is on for the credential in use. What cannot be read is off.
pub fn is_on(home: &Path) -> bool {
    let Ok(Some(stored)) = local::read_secret::<Stored>(home, FILE) else {
        return false;
    };
    let state = local::state(home).ok().flatten();
    stored.remote_format == 1
        && state.is_some_and(|one| !one.signed_out && one.credential_digest == stored.credential)
}
