//! Verify the credential and a complete machine document before changing the home.
use super::{
    Login, apply, computer,
    device::{self, Credential},
    directories::{self, Finish},
    host::{self, Device, Discovery, Machine, Result},
    import::{self, Offer},
    local::{self, Source, State},
    output::{Mark, Style, View, lost, say},
    project, steps, updates,
};
use crate::{
    chat::machine::{self, NewKey},
    control::prepare,
    profile::{
        files::{self, Project},
        model::CaptureMode,
    },
    store::time::Stamp,
};
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    path::Path,
};

struct Session<'a> {
    observed: &'a Option<local::CaptureOff>,
    args: &'a Login,
    automatic: bool,
    home: &'a Path,
    url: &'a str,
    agent: ureq::Agent,
    discovery: Discovery,
    prior: Option<&'a State>,
    intent: Option<Value>,
    /// An import the host finished, whose directories this login binds (L1d).
    finishing: Option<Finish>,
}

impl Session<'_> {
    fn capture_preference(&self) -> Result<bool> {
        match self.args.capture.as_deref() {
            Some("off") => Ok(false),
            Some("on") => Ok(&local::off_revision(self.home)? == self.observed),
            _ => Ok(self.prior.is_none_or(|s| s.capture) && !local::capture_off(self.home)?),
        }
    }
    fn credential(
        &self,
        chat: Option<&NewKey>,
        out: &mut impl Write,
        ui: &mut View<impl Write>,
    ) -> Result<(String, Source, Option<Credential>)> {
        if self.args.refresh {
            let state = self.prior.ok_or("no managed login to refresh")?;
            steps::sign_in(ui, true).map_err(lost)?;
            return Ok((state.token(self.home)?, state.credential_source, None));
        }
        if let Some(value) = local::environment() {
            if !device::token_ok(&value) {
                return Err("invalid machine credential".into());
            }
            steps::sign_in(ui, false).map_err(lost)?;
            return Ok((value, Source::Environment, None));
        }
        if self.args.non_interactive {
            return Err("non-interactive login requires NEOSIAN_LOGIN_TOKEN".into());
        }
        let cred = device::authorize(
            &self.agent,
            self.url,
            &self.discovery,
            self.args.json,
            (self.intent.clone(), chat),
            out,
            ui,
        )?;
        Ok((cred.token.clone(), Source::File, Some(cred)))
    }

    fn assignments(
        &self,
        bearer: &str,
        etag: Option<&str>,
    ) -> Result<Option<(Machine, Option<String>)>> {
        let fetched = host::fetch(
            &self.agent,
            self.url,
            &self.discovery.machine_endpoint,
            bearer,
            etag,
        )?;
        if let Some((doc, _)) = &fetched
            && self.prior.is_some_and(|s| s.account.id != doc.account.id)
        {
            return Err("a different account manages this home; use another NEOSIAN_HOME or logout --forget".into());
        }
        Ok(fetched)
    }

    /// Whether this directory has a workspace of its own here already; that one stays.
    fn bound(&self, dir: &Path) -> bool {
        let registered = files::registry(self.home)
            .is_ok_and(|registry| registry.projects.iter().any(|p| dir.starts_with(&p.root)));
        let imported = |s: &State| s.imported.select(&s.managed, dir).is_some();
        registered || self.prior.is_some_and(imported)
    }

    fn checkout(
        &self,
        doc: &mut Machine,
        etag: &mut Option<String>,
        bearer: &str,
    ) -> Result<Option<Project>> {
        if self.args.refresh && self.args.workspace.is_none() || doc.profiles.is_empty() {
            return Ok(None);
        }
        let create = self.discovery.workspaces_endpoint.as_deref();
        let choice = project::select(
            doc,
            self.args.project.as_deref().unwrap_or(Path::new(".")),
            self.args.workspace.as_deref(),
            |dir| self.bound(dir),
            create.is_some(),
        )?;
        let Some(mut p) = choice else { return Ok(None) };
        if p.profile == "new" {
            let endpoint = create.ok_or("this host does not offer workspace creation")?;
            p.profile = project::create(&self.agent, endpoint, bearer, &p.root)?;
            let (updated, tag) = self
                .assignments(bearer, None)?
                .ok_or("expected updated machine assignments")?;
            if doc.account.id != updated.account.id || !updated.profiles.contains_key(&p.profile) {
                return Err("new workspace is not assigned to the authenticated account".into());
            }
            *doc = updated;
            *etag = tag;
        }
        Ok(Some(p))
    }

    fn install(
        &self,
        token: &str,
        credential_source: Source,
        issued: &mut Option<Credential>,
        ui: &mut View<impl Write>,
    ) -> Result<Value> {
        let args = self.args;
        let capture = self.capture_preference()?;
        let endpoint = &self.discovery.machine_endpoint;
        let conditional = if self.finishing.is_some() {
            None
        } else {
            super::conditional::etag(self.prior, args, capture, endpoint)
        };
        let Some((mut doc, mut etag)) = self.assignments(token, conditional)? else {
            let mut s = self
                .prior
                .expect("conditional refresh has an existing login")
                .clone();
            s.refreshed_at = Stamp::now().iso();
            s.discovery = self.discovery.clone();
            local::write(self.home, local::STATE, &s)?;
            steps::unchanged(ui, &s.account.email).map_err(lost)?;
            return Ok(
                json!({"event":"refreshed","updated":false,"account":s.account,"device":s.device,"managed":s.managed}),
            );
        };
        steps::connected(ui, args.refresh, &self.discovery.name, &doc.account.email)
            .map_err(lost)?;
        let project = self.checkout(&mut doc, &mut etag, token)?;
        let finishing = self.finishing.as_ref();
        let (imported, finished) =
            directories::settle(self.home, self.prior, &doc, finishing, project.as_ref())?;
        if let Some(c) = issued {
            c.account_id = doc.account.id.clone();
            c.import_approved = doc.import_approved;
        }
        let capture = self.capture_preference()?;
        let shared_tools = doc.profiles.values().any(|profile| {
            profile.capture.mode == CaptureMode::Shared && profile.capture.includes_tools()
        });
        let mut notice = doc.notice.replace("\r\n", "\n");
        let unseen = self.automatic
            && self.prior.is_none_or(|s| {
                s.notice != notice
                    || shared_tools && !host::recorded_as_much(s.capabilities.as_deref())
            });
        if notice.trim().is_empty()
            || notice.len() > 8192
            || notice.chars().any(|c| c.is_control() && c != '\n')
            || unseen
            // Nothing to record: the notice is shown when that changes.
            || doc.profiles.is_empty()
        {
            notice.clear();
        }
        let permitted = capture && !doc.capture_locked_off && !notice.is_empty();
        let needs_records = permitted && shared_tools;
        // A sealed log always holds records, and nobody else could say so.
        let records = needs_records
            && (doc.logs_endpoint.is_some() || host::records(&self.agent, &doc.state_url, token)?);
        let recording = apply::capture(&mut doc.profiles, permitted, records)?;
        if !self.automatic && !doc.profiles.is_empty() {
            steps::notice(ui, &self.discovery.name, &notice)
                .map_err(|_| "cannot display capture notice")?;
        }
        if notice.is_empty() || needs_records && !records {
            etag = None;
        }
        let device = doc
            .device
            .clone()
            .or_else(|| {
                issued.as_ref().map(|c| Device {
                    id: c.token_id.clone(),
                    name: c.name.clone(),
                })
            })
            .or_else(|| {
                self.prior
                    .filter(|_| args.refresh)
                    .and_then(|s| s.device.clone())
            });
        let state = State {
            login_format: 1,
            host: self.url.into(),
            discovery: self.discovery.clone(),
            account: doc.account.clone(),
            device,
            state_url: doc.state_url.clone(),
            feedback_endpoint: doc.feedback_endpoint.clone(),
            logs_endpoint: doc.logs_endpoint.clone(),
            default_profile: doc.default_profile.clone(),
            managed: doc.profiles.keys().cloned().collect(),
            installed: Default::default(),
            projects: vec![],
            capture,
            notice,
            etag,
            capabilities: Some(host::CAPABILITIES.into()),
            refreshed_at: Stamp::now().iso(),
            refresh_after_seconds: doc.refresh_after_seconds,
            credential_source,
            credential_digest: local::digest(token.as_bytes()),
            signed_out: false,
            imported,
        };
        let removed = self
            .prior
            .iter()
            .flat_map(|s| s.managed.difference(&state.managed))
            .collect::<Vec<_>>();
        let mut report = json!({"event":if args.refresh {"refreshed"} else {"connected"},"updated":true,
            "account":state.account,"device":state.device,"default_profile":state.default_profile,
            "managed":state.managed,"removed":removed,"project":project,"capture":if recording {"per_profile"} else {"off"}});
        // Absent for an account with workspaces, whose lines stay as they were.
        if let Some(plan) = &doc.plan {
            report["plan"] = json!(plan);
        }
        let old_unavailable = apply::install(
            self.home,
            self.prior,
            state,
            doc.profiles,
            project,
            issued.as_ref(),
        )?;
        if old_unavailable {
            ui.mark(Mark::Warn, &say("prior_unavailable"))
                .map_err(|_| "cannot display credential retirement result")?;
        }
        if let Some(finished) = finished {
            // Only once the assignments and bindings are installed.
            if let Err(e) = import::finished(self.home) {
                ui.mark(Mark::Warn, &e).map_err(lost)?;
            }
            report["import"] = finished;
        }
        Ok(report)
    }
}

/// The host's name for the first line, as far as it is known before it is asked.
pub(super) fn called(args: &Login) -> String {
    let home = files::home().ok();
    let prior = home.and_then(|home| local::state(&home).ok().flatten());
    let url = args.host.clone().or(prior.map(|state| state.host));
    let url = url.unwrap_or_else(|| host::DEFAULT.into());
    let name = url.split_once("://").map_or(url.as_str(), |(_, name)| name);
    name.trim_end_matches('/').to_owned()
}

/// The login, and the import it offered (L1c) with the person's choice, which
/// the caller acts on once the machine is installed.
pub(super) fn run(
    args: &Login,
    automatic: bool,
    out: &mut impl Write,
    ui: &mut View<impl Write>,
) -> Result<(Value, Option<Offer>)> {
    let home = files::home()?;
    let disable = args.capture.as_deref() == Some("off");
    let enable = args.capture.as_deref() == Some("on");
    if disable {
        local::disable_capture(&home)?;
        ui.line(&say("capture_disabled"))
            .and_then(|()| ui.flush())
            .map_err(|_| "cannot display local recording preference")?;
    }
    let observed = if enable {
        local::off_revision(&home)?
    } else {
        None
    };
    let op = if automatic || disable {
        local::try_lock(&home)?
    } else {
        local::lock(&home)?
    };
    // A copy no journal names never got its yes or no: it goes first (L1e).
    if !automatic && import::orphan(&home)? && args.verbose {
        ui.mark(Mark::Ok, &say("orphan_removed")).map_err(lost)?;
    }
    apply::recover(&home)?;
    if !automatic {
        super::retire::drain(&home, |w| ui.mark(Mark::Warn, w))?;
    }
    let state = local::state(&home)?;
    let prior = state.as_ref();
    if args.refresh && prior.is_none() {
        return Err("no managed login to refresh".into());
    }
    let is_due = |s: &State| s.due() || local::has_changed(&home);
    if automatic && prior.is_some_and(|s| !is_due(s) || s.signed_out) {
        return Ok((Value::Null, None));
    }
    let url = args
        .host
        .as_deref()
        .or_else(|| prior.map(|s| s.host.as_str()))
        .unwrap_or(host::DEFAULT);
    if prior.is_some_and(|s| s.host != url) {
        return Err(
            "a different host manages this home; use another NEOSIAN_HOME or logout --forget"
                .into(),
        );
    }
    if !args.refresh && args.non_interactive && local::environment().is_none() {
        return Err("non-interactive login requires NEOSIAN_LOGIN_TOKEN".into());
    }
    let agent = host::agent(if automatic { 3 } else { 15 })?;
    let discovery = if automatic {
        prior
            .expect("only refresh can be automatic")
            .discovery
            .clone()
    } else {
        Discovery::get(&agent, url)?
    };
    let finishing = if automatic {
        None
    } else {
        import::finishing(args, &home, url)?
    };
    // Measured before the device start: the approval page asks, and only an
    // account that includes memory (which nobody knows before the sign-in).
    let offer = if automatic || finishing.is_some() {
        None
    } else {
        import::offer(args, prior, &discovery, url, &home, ui)?
    };
    let session = Session {
        args,
        observed: &observed,
        automatic,
        home: &home,
        url,
        agent,
        discovery,
        prior,
        intent: offer.as_ref().map(Offer::intent),
        finishing,
    };
    let chat = session.discovery.chat_endpoint.as_ref();
    let chat = chat.map(|_| NewKey::make());
    let (token, source, mut issued) = session.credential(chat.as_ref(), out, ui)?;
    let mut installed = session.install(&token, source, &mut issued, ui);
    let unused = if installed.is_err() && !local::path(&home, local::JOURNAL)?.exists() {
        issued.as_ref()
    } else {
        None
    };
    if let Some(cred) = unused
        && host::revoke(
            &session.agent,
            &session.discovery.revocation_endpoint,
            &cred.token,
        )
        .is_err()
    {
        ui.mark(Mark::Warn, &say("unused_unrevoked"))
            .map_err(|_| "cannot display revocation result")?;
    }
    if let Ok(report) = &mut installed {
        local::forget_change(&home)?;
        let offer = computer::Offer {
            endpoint: session.discovery.computer_endpoint.as_deref(),
            kept: automatic,
            said: issued.is_some(),
        };
        computer::tell(&session.agent, &home, url, &offer, &token);
        super::unblock::changed(&home, prior, report);
        super::unblock::signed_in(&home, args);
        if !automatic {
            super::retire::drain(&home, |w| ui.mark(Mark::Warn, w))?;
        }
        let settled = issued.as_ref().map(|_| {
            machine::settle(&home, chat.as_ref(), || {
                let _ = steps::handover(ui);
            })
        });
        if issued.is_some() {
            let settled = settled.flatten();
            if let Some(settled) = &settled {
                report["messages"] = json!(settled.messages);
            }
            let remote = settled.and_then(|settled| settled.remote);
            if let Some(found) = prepare::after_login(&home, remote.as_ref()) {
                report["remote"] = found;
            }
            let updates = session.discovery.updates_endpoint.as_deref();
            let updates = updates.filter(|_| updates::asked(&session.discovery));
            if let Some(endpoint) = updates {
                report["updates"] = json!(updates::settle(&session.agent, &home, endpoint, &token));
            }
        }
        let has_logs = |login: &State| login.logs_endpoint.is_some();
        if local::state(&home)?.as_ref().is_some_and(has_logs)
            && (issued.is_some() || !prior.is_some_and(has_logs))
        {
            // It ends at once where this machine may not read yet.
            crate::sealed_log::fetch::spawn(&home);
            report["encryption"] = json!("full");
        }
        if enable {
            local::enable_capture(&home, &observed)?;
        }
        if local::capture_off(&home)? {
            report["capture"] = json!("off");
        }
        if !automatic && report["updated"] == true && report["plan"].is_null() {
            steps::recording(ui, report["capture"] == "off")
                .map_err(|_| "cannot display capture policy")?;
        }
    }
    // The offer keeps the lock and the credential just approved until its
    // journal is written (L1e, N1).
    let digest = local::digest(token.as_bytes());
    let offer = offer.map(|mut offer| {
        offer.held = Some(op);
        offer.credential = Some(digest);
        offer.approved = issued.as_ref().is_some_and(|c| c.import_approved);
        offer
    });
    installed.map(|report| (report, offer))
}

pub fn refresh_if_due(home: &Path) -> bool {
    let Ok(Some(s)) = local::state(home) else {
        return false;
    };
    !s.signed_out
        && (s.due() || local::has_changed(home))
        && run(
            &Login {
                refresh: true,
                ..Default::default()
            },
            true,
            &mut io::sink(),
            &mut View::new(io::sink(), Style::PLAIN),
        )
        .is_ok()
}
