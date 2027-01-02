//! This machine's own key, and whether the person lets it read their chats.
//!
//! The key is made for one credential and kept beside it. The page the person
//! approves it on gets the public half and a proof after `#`, a part no
//! browser sends to a server; the keyring that comes back carries that proof.

use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::crypto::{self, b64, random};
use super::host::{Fail, Host, Result};
pub use super::keys::Remote;
use super::keys::{Holder, Keyring};
use crate::login::local::{self, State};
use crate::sealed_log::names::Told;

const FILE: &str = "chat.toml";
/// The page that approves a sign-in hands the keys over once the person has
/// unlocked them there, often a few seconds after the approval.
const HANDOVER: Duration = Duration::from_secs(20);
const LOOK: Duration = Duration::from_secs(1);

#[derive(Deserialize, Serialize)]
struct Stored {
    chat_format: u32,
    /// The credential this key was made for; another one gets its own.
    credential: String,
    secret: String,
    /// Whether this machine has opened the person's keyring.
    #[serde(default)]
    opened: bool,
    /// The newest keys it has opened. The host keeps every sealed keyring it
    /// ever got, and one from before a machine was removed still opens here:
    /// what is written with it, the removed machine could read.
    #[serde(default)]
    generation: u64,
}

impl Stored {
    /// Take note that keys of `generation` were opened here, and refuse older ones
    /// than the newest that were.
    fn has_opened(&self, home: &Path, generation: u64) -> Result<()> {
        if self.opened && generation == self.generation {
            return Ok(());
        }
        // Read anew and alone: of two calls at once the one with the older keys
        // must not have the last word.
        let _lock = local::lock_secret(home, "chat.lock").map_err(Fail::Said)?;
        let kept = local::read_secret::<Self>(home, FILE).map_err(Fail::Said)?;
        let kept = kept.filter(|kept| kept.credential == self.credential);
        let mut kept = kept.ok_or_else(|| Fail::said("needs_connect"))?;
        if generation < kept.generation {
            return Err(Fail::said("old_keys"));
        }
        if !kept.opened || generation > kept.generation {
            (kept.opened, kept.generation) = (true, generation);
            local::write_secret(home, FILE, &kept).map_err(Fail::Said)?;
        }
        Ok(())
    }
}

/// A key not yet stored: made before a sign-in, kept once it succeeded.
pub struct NewKey {
    secret: crypto::Key,
    holder: Holder,
    once: Once,
}

/// A word for one link alone. It is never stored: what the browser hands over with it
/// answers that link and nothing else.
pub struct Once(String);

impl Once {
    fn make() -> Self {
        Self(b64(&random::<32>()))
    }

    fn fragment(&self, holder: &Holder) -> String {
        format!("{}.{}", fragment(holder), self.0)
    }

    fn answered(&self, keyring: &Keyring) -> Option<Remote> {
        let remote = keyring.remote.clone();
        remote.filter(|remote| remote.once == self.0)
    }
}

impl NewKey {
    pub fn make() -> Self {
        let secret = random();
        Self {
            secret,
            holder: Holder::of(&secret),
            once: Once::make(),
        }
    }

    pub fn fragment(&self) -> String {
        self.once.fragment(&self.holder)
    }

    /// Keep it for the login just installed under `home`.
    pub fn keep(&self, home: &Path, state: &State) -> crate::login::Done {
        let stored = Stored {
            chat_format: 1,
            credential: state.credential_digest.clone(),
            secret: b64(&self.secret),
            opened: false,
            generation: 0,
        };
        local::write_secret(home, FILE, &stored)
    }
}

fn fragment(holder: &Holder) -> String {
    format!("#k={}.{}", holder.public, holder.proof)
}

fn stored(home: &Path, state: &State) -> Result<Option<(Stored, Holder)>> {
    let Some(found) = local::read_secret::<Stored>(home, FILE).map_err(Fail::Said)? else {
        return Ok(None);
    };
    if found.chat_format != 1 || found.credential != state.credential_digest {
        return Ok(None);
    }
    let secret = crypto::key(&found.secret).map_err(|_| Fail::said("needs_connect"))?;
    let holder = Holder::of(&secret);
    Ok(Some((found, holder)))
}

/// Forget the key: at logout, or when another account signs in.
pub fn forget(home: &Path) -> crate::login::Done {
    super::cards::forget(home);
    // Without the key no hook puts another one there.
    let key = local::remove(home, FILE);
    super::looked::forget(home).map_err(|_| "cannot remove the pictures that wait")?;
    key
}

#[derive(Deserialize)]
struct Registered {
    account_id: String,
    ready: bool,
    sealed: Option<String>,
}

/// Where this machine stands with the person's chats.
pub enum Standing {
    Open(Keyring),
    /// Nobody allowed it yet: the page to open, with this machine's key.
    Waiting(String),
    /// The person has not set messages up.
    NotSetUp,
}

pub struct Machine {
    pub state: State,
    pub host: Host,
}

/// The signed-in machine and its host's chat routes.
pub fn signed_in(home: &Path, seconds: u64) -> Result<Machine> {
    let state = local::state(home)
        .map_err(Fail::Said)?
        .ok_or_else(|| Fail::said("needs_login"))?;
    let token = state.token(home).map_err(|_| Fail::said("needs_login"))?;
    let endpoint = state
        .discovery
        .chat_endpoint
        .as_deref()
        .ok_or_else(|| Fail::said("needs_host"))?;
    let mut host = Host::new(endpoint, token, seconds)?;
    host.names = Told::to(home, &state);
    Ok(Machine { state, host })
}

/// Whether this machine has a key for the host it is signed in to, and has
/// opened the person's keyring with it. Asks nobody.
fn known(home: &Path) -> Option<bool> {
    let state = local::state(home).ok().flatten()?;
    let offered = !state.signed_out && state.discovery.chat_endpoint.is_some();
    let (found, _) = stored(home, &state).ok().flatten().filter(|_| offered)?;
    Some(found.opened)
}

pub fn opened(home: &Path) -> bool {
    known(home) == Some(true)
}

/// Whether this machine may read the person's chats: it did before, or it
/// has a key and the host holds a copy sealed to it now.
pub fn allowed(home: &Path) -> bool {
    match known(home) {
        Some(false) => signed_in(home, 3).is_ok_and(|machine| machine.keyring(home).is_ok()),
        found => found == Some(true),
    }
}

/// Whether the signed-in host offers chats.
pub fn offered(home: &Path) -> bool {
    let state = local::state(home).ok().flatten();
    state.is_some_and(|state| !state.signed_out && state.discovery.chat_endpoint.is_some())
}

/// Whether the signed-in account includes messages and no workspaces.
pub fn messages_only(home: &Path) -> bool {
    let state = local::state(home).ok().flatten();
    state.is_some_and(|state| !state.signed_out && state.default_profile.is_none())
}

/// What a sign-in left: where the messages stand, and what the browser gave this
/// computer for remote control.
pub struct Settled {
    pub messages: &'static str,
    pub remote: Option<Remote>,
}

/// After a sign-in: keep the key its link carried and register it, so the
/// person's browser and this machine find each other in either order. It waits
/// a moment for a browser that is about to hand the keys over, and says so
/// with `waits`. The answer says what is left to do; none when the host has no
/// chats.
pub fn settle(home: &Path, key: Option<&NewKey>, waits: impl FnOnce()) -> Option<Settled> {
    let Some(key) = key else {
        let _ = forget(home);
        return None;
    };
    let kept = local::state(home).and_then(|state| match state {
        Some(state) => key.keep(home, &state),
        None => Err(String::new()),
    });
    let look = || signed_in(home, 15)?.standing(home, false);
    let mut standing = kept.map_err(Fail::Said).and_then(|()| look());
    if matches!(standing, Ok(Standing::Waiting(_))) {
        waits();
    }
    let until = Instant::now() + HANDOVER;
    while matches!(standing, Ok(Standing::Waiting(_))) && Instant::now() < until {
        std::thread::sleep(LOOK);
        match look() {
            Err(Fail::Unreachable) => {} // A moment without the host changes nothing.
            found => standing = found,
        }
    }
    let remote = match &standing {
        Ok(Standing::Open(keyring)) => key.once.answered(keyring),
        _ => None,
    };
    let messages = match standing {
        Ok(Standing::Open(_)) => "ready",
        Ok(Standing::Waiting(_)) => "waiting",
        Ok(Standing::NotSetUp) => "setup",
        Err(_) => "unknown",
    };
    Some(Settled { messages, remote })
}

/// A link by which the person's browser lets this signed-in computer be directed.
pub struct Asking {
    machine: Machine,
    once: Once,
    pub page: String,
}

impl Asking {
    pub fn open(home: &Path) -> Result<Self> {
        let machine = signed_in(home, 15)?;
        machine.standing(home, true)?;
        let page = machine.state.discovery.chat_connect_uri.as_deref();
        let page = page.ok_or_else(|| Fail::said("needs_host"))?;
        let found = stored(home, &machine.state)?;
        let (_, holder) = found.ok_or_else(|| Fail::said("needs_connect"))?;
        let once = Once::make();
        let page = format!("{page}{}", once.fragment(&holder));
        Ok(Self {
            machine,
            once,
            page,
        })
    }

    /// What the browser handed over for this link, once it did.
    pub fn answer(&self, home: &Path) -> Result<Option<Remote>> {
        Ok(match self.machine.standing(home, false)? {
            Standing::Open(keyring) => self.once.answered(&keyring),
            _ => None,
        })
    }
}

impl Machine {
    /// Register this machine's key, making one when `make` allows it, and
    /// open the keyring the person sealed to it.
    pub fn standing(&self, home: &Path, make: bool) -> Result<Standing> {
        let (found, holder) = match stored(home, &self.state)? {
            Some(found) => found,
            None if make => {
                NewKey::make().keep(home, &self.state).map_err(Fail::Said)?;
                stored(home, &self.state)?.ok_or_else(|| Fail::said("needs_connect"))?
            }
            None => return Err(Fail::said("needs_connect")),
        };
        let answer: Registered = self
            .host
            .post("machine", &json!({"public_key": holder.public}))?;
        if answer.account_id != self.state.account.id {
            return Err(Fail::said("needs_login"));
        }
        let Some(sealed) = answer.sealed else {
            if !answer.ready {
                return Ok(Standing::NotSetUp);
            }
            let page = self.state.discovery.chat_connect_uri.as_deref();
            let page = page.ok_or_else(|| Fail::said("needs_host"))?;
            return Ok(Standing::Waiting(format!("{page}{}", fragment(&holder))));
        };
        // A keyring without this machine's proof was not sealed by the person.
        let keyring = Keyring::open(&answer.account_id, &holder, &sealed)
            .map_err(|_| Fail::said("needs_connect"))?;
        found.has_opened(home, keyring.generation())?;
        if !found.opened && self.state.logs_endpoint.is_some() {
            // Now it can read what the person's projects are called.
            local::note_change(home);
        }
        Ok(Standing::Open(keyring))
    }

    pub fn keyring(&self, home: &Path) -> Result<Keyring> {
        match self.standing(home, false)? {
            Standing::Open(keyring) => Ok(keyring),
            Standing::Waiting(_) => Err(Fail::said("needs_connect")),
            Standing::NotSetUp => Err(Fail::said("needs_setup")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FILE, Fail, Stored, local};
    use crate::testing::Scratch;

    #[test]
    fn the_newest_keys_a_machine_opened_stay_the_oldest_it_takes() {
        let scratch = Scratch::new("chat-generation");
        let home = scratch.path();
        // As an earlier neosian kept it.
        let text = "chat_format = 1\ncredential = \"c\"\nsecret = \"s\"\nopened = true\n";
        let early: Stored = toml::from_str(text).unwrap();
        assert_eq!(early.generation, 0);
        local::write_secret(home, FILE, &early).unwrap();
        let kept = || local::read_secret::<Stored>(home, FILE).unwrap().unwrap();
        let old = || Fail::said("old_keys").text();
        assert!(early.has_opened(home, 4).is_ok());
        assert_eq!((kept().generation, kept().opened), (4, true));
        for older in [1, 3] {
            assert_eq!(kept().has_opened(home, older).unwrap_err().text(), old());
        }
        assert!(kept().has_opened(home, 4).is_ok() && kept().has_opened(home, 6).is_ok());
        // A call that read the file before another one opened newer keys.
        assert_eq!(early.has_opened(home, 5).unwrap_err().text(), old());
        assert_eq!(kept().generation, 6);
        // Another sign-in meanwhile has its own key, and its own beginning.
        let other = Stored {
            credential: "d".into(),
            generation: 0,
            opened: false,
            ..kept()
        };
        local::write_secret(home, FILE, &other).unwrap();
        assert!(early.has_opened(home, 9).is_err());
        assert_eq!((kept().generation, kept().opened), (0, false));
    }
}
