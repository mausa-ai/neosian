//! What a computer needs before its sessions can be directed: the person's key, which
//! their browser hands over at a sign-in, and a plugin in each agent. The plugins stay
//! while remote control is off, because through them it can be turned on again.

use std::path::Path;

use serde_json::{Value, json};

use super::{signed_in, switch};
use crate::chat::host::{Fail, Result};
use crate::chat::machine::Remote;
use crate::clients::{context::Context, remote_install};
use crate::login::local;

/// How the switch stands at the host after it heard of it here.
#[derive(serde::Deserialize)]
pub struct Told {
    pub on: bool,
}

/// Tell the host how the switch stands here. It answers what the person did last,
/// here or in the web app.
pub fn tell(home: &Path, switch: &switch::Switch) -> Result<Told> {
    signed_in(home, 15)?.host.put("machine", &switch.said())
}

pub fn context() -> std::result::Result<Context, String> {
    let mut context = Context::new().map_err(|error| error.to_string())?;
    context.binary(None)?;
    Ok(context)
}

/// The agents that can be directed now, and those that could not be prepared.
#[derive(Default)]
pub struct Prepared {
    pub agents: Vec<&'static str>,
    pub failed: Vec<(&'static str, String)>,
}

/// Install what each agent needs in which neosian is set up.
pub fn agents(context: &Context) -> Prepared {
    let mut found = Prepared::default();
    let clients = remote_install::CLIENTS.into_iter();
    for client in clients.filter(|client| remote_install::expected(client, context)) {
        match remote_install::install(client, context) {
            Ok(()) => found.agents.push(client),
            Err(why) => found.failed.push((client, why)),
        }
    }
    found
}

/// After a sign-in, with what the browser handed over: the switch stands as the person
/// left it on the page. Without it this computer has none. Answers what to report.
pub fn after_login(home: &Path, remote: Option<&Remote>) -> Option<Value> {
    let state = local::state(home).ok().flatten()?;
    let offered = state.discovery.remote_endpoint.is_some();
    let Some(remote) = remote.filter(|_| offered) else {
        let _ = switch::forget(home);
        return None;
    };
    let key = (&*remote.signer, &*remote.passkey);
    let kept = switch::keep(home, &state, key, remote.on);
    let told = kept.map_err(Fail::Said).and_then(|now| tell(home, &now));
    if let Err(fail) = told
        && fail.code() != Fail::Unreachable.code()
    {
        let _ = switch::forget(home);
        return Some(json!({"on": false, "error": super::words::why(&fail)}));
    }
    let done = context()
        .map(|context| agents(&context))
        .unwrap_or_default();
    let failed: Vec<_> = done.failed.iter().map(|(client, _)| client).collect();
    Some(json!({"on": remote.on, "agents": done.agents, "failed": failed}))
}

/// Whether an agent that is set up now can be directed from the person's page too.
pub fn can(home: &Path) -> bool {
    switch::read(home).is_some()
}

/// At a sign-out: nothing of it stays, here or in the agents.
pub fn forget(home: &Path) -> std::result::Result<(), String> {
    switch::forget(home)?;
    super::given::forget(home).map_err(|_| "cannot remove the files that you gave your agents")?;
    if let Ok(context) = context() {
        for client in remote_install::CLIENTS {
            // One that stays does nothing without the switch.
            let _ = remote_install::remove(client, &context);
        }
    }
    Ok(())
}
