//! This computer's own switch, beside its credential, with the public half of the
//! person's key. The host knows how it stands and has no say in it: turning it on
//! takes the person at this computer or their passkey. Turned off here, it is off
//! without a network and whatever the host says.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::signed::{Place, Yes};
use crate::chat::crypto::{b64, random};
use crate::login::local::{self, State};

const FILE: &str = "remote.toml";
const LOCK: &str = "remote.lock";
/// The first format had no key of the person, so what it let on is off.
const FORMAT: u32 = 2;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Switch {
    remote_format: u32,
    /// The credential it is for; another sign-in has its own.
    credential: String,
    /// The public half of the person's key, and the passkey it comes from.
    pub signer: String,
    pub passkey: String,
    /// A new one at every change, so that no yes counts twice.
    pub number: String,
    pub on: bool,
}

fn number() -> String {
    b64(&random::<32>())
}

impl Switch {
    pub fn new(signer: &str, passkey: &str, credential: &str, on: bool) -> Self {
        Self {
            remote_format: FORMAT,
            credential: credential.into(),
            signer: signer.into(),
            passkey: passkey.into(),
            number: number(),
            on,
        }
    }

    /// How it stands, as the host is told.
    pub fn said(&self) -> Value {
        json!({"signer": self.signer, "passkey": self.passkey, "number": self.number,
            "on": self.on})
    }

    fn turned(mut self, home: &Path, on: bool) -> Result<Self, String> {
        (self.on, self.number) = (on, number());
        local::write_secret(home, FILE, &self)?;
        Ok(self)
    }
}

/// Keep what the person's browser handed over for the login of `state`.
pub fn keep(
    home: &Path,
    state: &State,
    (signer, passkey): (&str, &str),
    on: bool,
) -> Result<Switch, String> {
    let _lock = local::lock_secret(home, LOCK)?;
    let switch = Switch::new(signer, passkey, &state.credential_digest, on);
    local::write_secret(home, FILE, &switch)?;
    Ok(switch)
}

pub fn forget(home: &Path) -> Result<(), String> {
    local::remove(home, FILE)
}

/// The switch for the credential in use. What cannot be read is not there.
pub fn read(home: &Path) -> Option<Switch> {
    let stored = local::read_secret::<Switch>(home, FILE).ok().flatten()?;
    let state = local::state(home).ok().flatten()?;
    let mine = !state.signed_out && state.credential_digest == stored.credential;
    (stored.remote_format == FORMAT && mine).then_some(stored)
}

/// The person used it here. It counts after whatever they did in the web app.
pub fn turn(home: &Path, on: bool) -> Result<Option<Switch>, String> {
    let _lock = local::lock_secret(home, LOCK)?;
    read(home).map(|now| now.turned(home, on)).transpose()
}

/// The host says that the person turned it off in the web app. That needs no proof.
pub fn turned_off(home: &Path) -> Result<(), String> {
    let _lock = local::lock_secret(home, LOCK)?;
    match read(home).filter(|now| now.on) {
        Some(now) => now.turned(home, false).map(|_| ()),
        None => Ok(()),
    }
}

/// The host says that the person turned it on there. Only their passkey can say so,
/// and only for the switch as it stands here.
pub fn turned_on(home: &Path, place: &Place, yes: &Yes) -> Result<(), String> {
    let _lock = local::lock_secret(home, LOCK)?;
    match read(home).filter(|now| !now.on && place.is_yes(now, yes)) {
        Some(now) => now.turned(home, true).map(|_| ()),
        None => Ok(()),
    }
}
