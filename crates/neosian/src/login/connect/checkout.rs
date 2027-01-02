//! Which project the directory of a login belongs to.
use std::{io, path::Path};

use serde_json::Value;

use super::{Login, Machine, Result, Session, Source, Style, View, files, local, naming, project};
use crate::login::local::State;
use crate::profile::files::Project;
use crate::sealed_log::names::Told;

impl Session<'_> {
    /// Whether this directory has a workspace of its own here already; that one stays.
    fn bound(&self, dir: &Path) -> bool {
        let registered = files::registry(self.home)
            .is_ok_and(|registry| registry.projects.iter().any(|p| dir.starts_with(&p.root)));
        let imported = |s: &State| s.imported.select(&s.managed, dir).is_some();
        registered || self.prior.is_some_and(imported)
    }

    pub(super) fn checkout(
        &self,
        doc: &mut Machine,
        etag: &mut Option<String>,
        bearer: &str,
    ) -> Result<Option<Project>> {
        if self.args.refresh && self.args.workspace.is_none() || doc.profiles.is_empty() {
            return Ok(None);
        }
        let told = naming::told(self.home, self.prior, doc);
        if matches!(told, Told::NotAtAll) {
            // A new computer gets the keys at the end of its login, and looks again then.
            return Ok(None);
        }
        let create = self.discovery.workspaces_endpoint.as_deref();
        let choice = project::select(
            doc,
            self.args.project.as_deref().unwrap_or(Path::new(".")),
            self.args.workspace.as_deref(),
            |dir| self.bound(dir),
            create.is_some(),
            &told,
        )?;
        let Some(mut p) = choice else { return Ok(None) };
        if p.profile == "new" {
            let endpoint = create.ok_or("this host does not offer workspace creation")?;
            let made = project::create(&self.agent, endpoint, bearer, &p.root, &told)?;
            let (mut updated, tag) = self
                .assignments(bearer, None)?
                .ok_or("expected updated machine assignments")?;
            if doc.account.id != updated.account.id {
                return Err("new workspace is not assigned to the authenticated account".into());
            }
            p.profile = naming::with_new(self.home, self.prior, &mut updated, &made)?;
            *doc = updated;
            *etag = tag;
        }
        Ok(Some(p))
    }

    /// Once this computer may read: the projects that had no names before, and the one of
    /// this directory.
    pub(super) fn look_again(&self, token: &str, source: Source, report: &mut Value) -> Result<()> {
        let state = local::state(self.home)?;
        // One that the first look found or made is not made once more.
        let is_done = !report["project"].is_null();
        let workspace = match is_done {
            true => Some("none".to_owned()),
            false => self.args.workspace.clone(),
        };
        let args = Login {
            project: self.args.project.clone(),
            workspace,
            ..Login::default()
        };
        let again = Session {
            observed: &None,
            args: &args,
            automatic: false,
            home: self.home,
            url: self.url,
            agent: self.agent.clone(),
            discovery: self.discovery.clone(),
            prior: state.as_ref(),
            intent: None,
            finishing: None,
        };
        let mut quiet = View::new(io::sink(), Style::PLAIN);
        let found = again.install(token, source, &mut None, &mut quiet)?;
        let new = ["managed", "capture", "project"];
        for key in &new[..if is_done { 2 } else { 3 }] {
            report[*key] = found[*key].clone();
        }
        local::forget_change(self.home)
    }
}
