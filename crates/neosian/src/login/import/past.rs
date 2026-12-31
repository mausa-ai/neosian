//! What this machine has sent already. The local store stays after an import,
//! so without this every login would offer it once more, and a second import
//! would put the same memory there twice. After an import no login offers one
//! by itself, and `neosian login --import` offers what is new since.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::journal::{Journal, Unit};
use crate::login::host::Result;
use crate::login::local::{self, State};

const FILE: &str = "imported.toml";

#[derive(Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) struct Past {
    pub host: String,
    /// When the import began.
    pub at: String,
    /// The digest of each unit that the host has, by kind and name. Empty where
    /// the import was sent and nobody could ask how it ended.
    #[serde(default)]
    pub units: BTreeMap<String, String>,
}

fn key(unit: &Unit) -> String {
    format!("{}/{}", unit.kind, unit.name)
}

impl Past {
    /// Whether the host has this unit as it is now.
    pub fn holds(&self, unit: &Unit) -> bool {
        self.units.get(&key(unit)) == Some(&unit.sha256)
    }
}

/// Keeps what `journal` sent; `known` where the host said that it has it.
pub(crate) fn keep(home: &Path, journal: &Journal, known: bool) -> Result<()> {
    let mut past = read(home, &journal.host)?.unwrap_or_default();
    past.host.clone_from(&journal.host);
    past.at.clone_from(&journal.begun_at);
    let sent = journal.committed().into_iter().filter(|_| known);
    past.units
        .extend(sent.map(|unit| (key(unit), unit.sha256.clone())));
    local::write(home, FILE, &past)
}

/// The imports to `host` from this machine; None where there was none.
pub(crate) fn read(home: &Path, host: &str) -> Result<Option<Past>> {
    let found: Option<Past> = local::read(home, FILE)?;
    Ok(found.filter(|past| past.host == host))
}

/// Whether this machine's memory went to `host` before. An import from before
/// neosian 3.15.0 left only the directories that it bound.
pub(crate) fn sent(home: &Path, host: &str, prior: Option<&State>) -> Result<bool> {
    let bound = prior.is_some_and(|state| state.host == host && !state.imported.is_empty());
    Ok(bound || read(home, host)?.is_some())
}

/// For another account the same memory is new.
pub(crate) fn forget(home: &Path) -> Result<()> {
    local::remove(home, FILE)
}
