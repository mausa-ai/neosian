//! The offer to bring local memory along (the L1c slice of the L1 plan).
//! The terminal asks nothing: login measures the home and sends its totals
//! with the device start, and the approval page asks, since only there is
//! the account known, and one that includes messages alone has no place for
//! memory. The offer is made only when the host names an `import_endpoint`,
//! the home holds memory and the login is a person's (in a terminal, or with
//! `--import`). A refresh, an environment credential, `--non-interactive`,
//! `--json` without `--import` and any login whose stdin is not a terminal
//! never measure, never offer and never import, and neither does a login
//! after an import (`past.rs`).
//!
//! Nothing but the totals leaves the machine before the machine document
//! says that the approval included the import. An offer that is not taken up
//! leaves nothing behind: its snapshot is disposed of when the offer is
//! dropped, unless the journal took it over.

use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::copy::holds_store;
use super::journal::{Left, Unit};
use super::past;
use super::report::{self, Offered};
use super::snapshot::{self, Snapshot};
use super::units::{NO_TURNS, UNFIT, inventory};
use crate::login::Login;
use crate::login::host::{Discovery, Result};
use crate::login::local::{self, State};
use crate::login::output::{Mark, View, fill, host as shown, lost, say};

/// An offer: the snapshot, what it holds and, after the sign-in, the choice.
pub(crate) struct Offer {
    pub home: PathBuf,
    pub host: String,
    pub endpoint: String,
    /// The account the offer was made for, when the machine was connected.
    pub account: Option<String>,
    pub snapshot: Snapshot,
    pub units: Vec<Unit>,
    pub local: Vec<Left>,
    /// The journal holds the snapshot now; dropping the offer keeps it.
    pub armed: bool,
    /// The login lock, held from the login's start until the journal is
    /// written, so no other login acts in between (L1e, N1).
    pub held: Option<std::fs::File>,
    /// The digest of the credential this login just approved and installed.
    pub credential: Option<String>,
    /// The person chose the import on the approval page.
    pub approved: bool,
}

impl Offer {
    /// The counts the device start carries for the approval page.
    pub(crate) fn intent(&self) -> Value {
        let offered = Offered::of(&self.units);
        json!({"scopes": offered.scopes, "conversations": offered.conversations, "bytes": offered.bytes})
    }
}

impl Drop for Offer {
    fn drop(&mut self) {
        if !self.armed {
            let _ = snapshot::dispose(&self.home);
        }
    }
}

/// What `--import` adds in the terminal: what stays here by reason, the
/// secrets sentence, and where to choose.
fn told(ui: &mut View<impl Write>, units: &[Unit], local: &[Left], host: &str) -> io::Result<()> {
    for reason in [NO_TURNS, UNFIT] {
        let n = local.iter().filter(|l| l.reason == reason).count();
        if n > 0 {
            let words = [("count", report::count(n, "conversation"))];
            ui.say(&report::filled(&format!("memory_left_{reason}"), &words))?;
        }
    }
    if units.iter().any(|u| u.kind != "scope") {
        ui.say(&say("memory_secrets"))?;
    }
    ui.say(&fill("memory_choose", &[("host", &shown(host))]))
}

/// Makes the offer when this login may; None when it may not, or when the
/// home holds nothing to import.
pub(crate) fn offer(
    args: &Login,
    prior: Option<&State>,
    discovery: &Discovery,
    url: &str,
    home: &Path,
    ui: &mut View<impl Write>,
) -> Result<Option<Offer>> {
    if args.refresh || args.non_interactive || local::environment().is_some() {
        return Ok(None);
    }
    let Some(endpoint) = discovery.import_endpoint.clone() else {
        if args.import {
            let host = shown(&discovery.name);
            return Err(fill("import_unoffered", &[("host", &host)]));
        }
        return Ok(None);
    };
    let person = !args.json && io::stdin().is_terminal();
    if !(args.import || person) || !holds_store(home) {
        if args.import {
            ui.step(&say("step_memory")).map_err(lost)?;
            ui.mark(Mark::Ok, &say("memory_empty")).map_err(lost)?;
        }
        return Ok(None);
    }
    // It went there before: only a person who asks for it sends more.
    let sent = past::sent(home, url, prior)?;
    if sent && !args.import {
        return Ok(None);
    }
    ui.step(&say("step_memory"))
        .and_then(|()| ui.say(&say("memory_measuring")))
        .and_then(|()| ui.flush())
        .map_err(lost)?;
    // A snapshot no journal names never reached a host: take a fresh one.
    if super::journal::read(home)?.is_some() {
        return Err(fill("import_waiting", &[("host", &shown(url))]));
    }
    let mut offer = match measured(home) {
        Ok(offer) => offer,
        Err(reason) if args.import => return Err(reason),
        // Nobody asked for an import, so the login goes on without one.
        Err(reason) => {
            let line = fill("memory_unmeasured", &[("reason", &shown(&reason))]);
            ui.mark(Mark::Warn, &line).map_err(lost)?;
            return Ok(None);
        }
    };
    offer.host = url.to_string();
    offer.endpoint = endpoint;
    offer.account = prior.map(|s| s.account.id.clone());
    if let Some(past) = past::read(home, url)? {
        offer.units.retain(|unit| !past.holds(unit));
        if offer.units.is_empty() && !past.units.is_empty() {
            let line = fill("memory_sent", &[("at", &shown(&past.at))]);
            ui.mark(Mark::Ok, &line).map_err(lost)?;
            return Ok(None);
        }
    }
    if offer.units.is_empty() {
        if args.import {
            // What stays here is named with its reason, also when nothing goes (N6).
            report::named(ui, &offer.local).map_err(lost)?;
        }
        ui.mark(Mark::Ok, &say("memory_empty")).map_err(lost)?;
        return Ok(None);
    }
    let totals = Offered::of(&offer.units).words();
    ui.say(&report::filled("memory_offer", &totals))
        .map_err(lost)?;
    if args.import {
        told(ui, &offer.units, &offer.local, &discovery.name).map_err(lost)?;
    }
    Ok(Some(offer))
}

/// A fresh snapshot of the home and what it holds, for no host yet.
fn measured(home: &Path) -> Result<Offer> {
    snapshot::dispose(home).map_err(|f| f.message())?;
    let taken = snapshot::take(home).map_err(|f| f.message())?;
    let mut offer = Offer {
        home: home.to_path_buf(),
        host: String::new(),
        endpoint: String::new(),
        account: None,
        snapshot: taken,
        units: Vec::new(),
        local: Vec::new(),
        armed: false,
        held: None,
        credential: None,
        approved: false,
    };
    let made = inventory(&offer.snapshot, &mut |_, _, _| Ok(())).map_err(|e| e.text())?;
    offer.units = made
        .units
        .iter()
        .map(|u| Unit {
            kind: u.kind.into(),
            name: u.name.clone(),
            sha256: u.sha256.clone(),
            bytes: u.bytes,
        })
        .collect();
    offer.local = made
        .omitted
        .iter()
        .map(|o| Left {
            kind: o.kind.into(),
            name: o.name.clone(),
            reason: o.reason.into(),
        })
        .collect();
    Ok(offer)
}
