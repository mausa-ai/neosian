//! Remote control: a person directs their own open agents from their host's
//! page (DESIGN §40.59). The person writes there and nobody else; no tool and
//! no command here sends a prompt. This binary checks that a browser of theirs
//! signed what comes, carries it to the session's own plugin, and carries what the
//! session does to the page while they look.
//! It starts no turn, decides no permission and keeps nothing but in memory, and the
//! files that the person gave with a prompt.

pub mod attach;
pub mod cli;
#[cfg(unix)]
mod codex;
pub(crate) mod given;
mod kept;
#[cfg(unix)]
mod muse;
#[cfg(unix)]
mod pipe;
pub mod prepare;
#[cfg(unix)]
mod rpc;
mod sealed;
#[cfg(unix)]
mod session;
mod signed;
#[cfg(unix)]
mod start;
pub mod switch;
#[cfg(unix)]
mod typed;
mod words;

use std::path::Path;

use crate::chat::host::{Fail, Host, Result};
use crate::login::local::{self, State};

/// The signed-in machine, and its host's routes for this.
struct Signed {
    state: State,
    host: Host,
}

impl Signed {
    fn page(&self) -> &str {
        self.state.discovery.remote_uri.as_deref().unwrap_or("")
    }
}

fn signed_in(home: &Path, seconds: u64) -> Result<Signed> {
    let gone = || Fail::said("needs_login");
    let state = local::state(home).map_err(Fail::Said)?.ok_or_else(gone)?;
    let token = state.token(home).map_err(|_| gone())?;
    let endpoint = state.discovery.remote_endpoint.as_deref();
    let endpoint = endpoint.ok_or_else(|| Fail::Said(words::say("needs_host")))?;
    let host = Host::new(endpoint, token, seconds)?;
    Ok(Signed { state, host })
}
