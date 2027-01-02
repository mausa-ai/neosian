//! A profile's sources opened from their local bindings: every credential
//! is read before any store opens, and each store is opened once and kept
//! as its concrete kind, so the history source's record methods are the
//! same store the routed methods use.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use super::records::HistoryRecords;
use super::{Routed, denied};
use crate::login::local::{self, State as Login};
use crate::postgres::PostgresStore;
use crate::profile::files::Endpoint;
use crate::profile::resolve::Resolved;
use crate::remote::RemoteStore;
use crate::sealed_log::store::SealedStore;
use crate::state::State;
use crate::state::records::Source;
use crate::store::FileStore;
use crate::store::error::{Error, MemoryError};

/// How long another program may need to read the login anew.
const ANOTHER: Duration = Duration::from_secs(1);

enum Opening {
    File(std::path::PathBuf),
    Remote { url: String, token: String },
    Postgres { dsn: String, schema: String },
    Sealed(Box<SealedStore>),
}

impl Resolved {
    pub fn open(&self) -> Result<Arc<dyn State>, Error> {
        Ok(self.routed(|_| true)?)
    }

    /// The stores of the mounts alone, for a look at their messages; the
    /// history's own stays closed, as does one `absent` says is not there.
    pub fn open_mounts(&self) -> Result<Arc<dyn State>, Error> {
        let mounted = |id: &str| {
            let mut mounts = self.profile.mounts.iter();
            mounts.any(|mount| mount.source == id) && !self.absent(id)
        };
        Ok(self.routed(mounted)?)
    }

    /// Whether `source` is a folder that does not exist: it holds nothing, and
    /// opening it would make it.
    pub fn absent(&self, source: &str) -> bool {
        let binding = self.bindings.get(source).map(|binding| &binding.endpoint);
        matches!(binding, Some(Endpoint::File { root }) if !root.exists())
    }

    /// The profile opened for its history records: the routed store every
    /// other method goes through, and the record methods of its history
    /// source under the profile's authority. No history, no records.
    pub fn open_history(&self) -> Result<HistoryRecords, Error> {
        if self.profile.history.is_none() {
            return Err(denied());
        }
        Ok(HistoryRecords::new(self.routed(|_| true)?))
    }

    /// Where the sealed logs are, if the account has full encryption.
    fn logs_endpoint(&self) -> Option<&str> {
        self.login.as_ref()?.logs_endpoint.as_deref()
    }

    /// The store of an account with full encryption.
    fn sealed(&self) -> Result<SealedStore, Error> {
        let missing = || MemoryError::configuration("machine disconnected; run neosian login");
        let login = self.login.as_ref().ok_or_else(missing)?;
        let credential = self.machine_credential().ok_or_else(missing)?;
        SealedStore::of_login(login, credential)
    }

    /// The sealed logs, when the person chose full encryption after this computer last
    /// read its login. Nothing when it cannot be read now: the server then says why it
    /// refuses.
    fn gone_over(&self) -> Option<SealedStore> {
        let has_logs = |login: &Login| login.logs_endpoint.is_some();
        let login = self.login_with(has_logs).or_else(|| {
            local::note_change(&self.home);
            self.read_login();
            self.login_with(has_logs)
        })?;
        SealedStore::of_login(&login, self.machine_credential()?).ok()
    }

    /// Whether the person went back to Standard after this program read its login.
    fn gone_back(&self) -> bool {
        let has_none = |login: &Login| !login.signed_out && login.logs_endpoint.is_none();
        let knows = || self.login_with(has_none).is_some();
        if !knows() && local::has_changed(&self.home) {
            self.read_login();
        }
        knows()
    }

    /// The login of this computer as it is now, which a program that has been running does
    /// not know.
    fn login_with(&self, is_one: impl Fn(&Login) -> bool) -> Option<Login> {
        let login = local::state(&self.home).ok().flatten();
        login.filter(|login| is_one(login))
    }

    fn read_login(&self) {
        if !crate::login::refresh_if_due(&self.home) {
            // Another program of this computer may be reading it in this moment.
            std::thread::sleep(ANOTHER);
        }
    }

    fn routed(&self, opens: impl Fn(&str) -> bool) -> Result<Arc<Routed>, Error> {
        self.check().map_err(MemoryError::configuration)?;
        let mut openings = BTreeMap::new();
        for id in self.profile.sources.iter().filter(|id| opens(id)) {
            let credential = || {
                self.credential(id)
                    .and_then(|v| v.ok_or_else(|| "source requires a credential".into()))
                    .map_err(MemoryError::configuration)
            };
            let opening = match &self.bindings[id].endpoint {
                Endpoint::File { root } => Opening::File(root.clone()),
                Endpoint::Http { .. } if self.logs_endpoint().is_some() && !self.gone_back() => {
                    // It asks for the credential itself, each time it needs one.
                    credential()?;
                    Opening::Sealed(Box::new(self.sealed()?))
                }
                Endpoint::Http { url, .. } => Opening::Remote {
                    url: url.clone(),
                    token: credential()?,
                },
                Endpoint::Postgres { schema, .. } => Opening::Postgres {
                    dsn: credential()?,
                    schema: schema.clone(),
                },
            };
            openings.insert(id.clone(), opening);
        }
        let mut sources = BTreeMap::new();
        for (id, opening) in openings {
            let source = match opening {
                Opening::Sealed(store) => Source::Sealed(store),
                Opening::File(root) => Source::File(FileStore::open(&root)?),
                Opening::Remote { url, token } => {
                    let store =
                        RemoteStore::profile_connect(&url, &token, self.machine_credential())?;
                    let sealed = store.has_full_encryption().then(|| self.gone_over());
                    match sealed.flatten() {
                        Some(sealed) => Source::Sealed(Box::new(sealed)),
                        None => Source::Remote(Box::new(store)),
                    }
                }
                Opening::Postgres { dsn, schema } => {
                    Source::Postgres(Box::new(PostgresStore::open(&dsn, &schema)?))
                }
            };
            sources.insert(id, source);
        }
        Ok(Arc::new(Routed {
            profile: self.profile.clone(),
            sources,
        }))
    }
}
