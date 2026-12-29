//! A question of Muse's that is open, and what its page answered.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use super::asks;
use crate::control::session::{Ask, Session};

pub type Answers = BTreeMap<String, String>;

pub struct Open {
    id: String,
    /// Its ID on the page. One that is asked again has a new one.
    pub key: String,
    pub params: Value,
    pub ask: Ask,
    pub call: bool,
    /// What the page answered, until Muse has it.
    pub page: Option<(bool, Option<Answers>)>,
    times: u32,
}

impl Open {
    pub fn new(id: &str, params: &Value, call: bool, folder: &Path) -> Self {
        let ask = if call {
            asks::permission(params, folder)
        } else {
            asks::question(params)
        };
        Self {
            id: id.into(),
            key: format!("muse-{id}"),
            params: params.clone(),
            ask,
            call,
            page: None,
            times: 0,
        }
    }

    /// Whether the page showed all of this step. Muse asks for each command of one line
    /// by itself and sends the whole line each time.
    pub fn covers(&self, step: &Value, folder: &Path) -> bool {
        let now = asks::permission(step, folder);
        let all = |ask: &Ask| {
            let sides = (ask.before.clone(), ask.change.clone());
            (
                ask.tool.clone(),
                ask.detail.clone(),
                sides,
                ask.more.clone(),
            )
        };
        all(&self.ask) == all(&now)
    }

    /// Its answer did not count, and nobody else gave one: it is asked again, as `ask`
    /// if that is something else now.
    pub fn again(&mut self, session: &mut Session, why: Option<&str>, ask: Option<Ask>) {
        self.page = None;
        if let Some(ask) = ask {
            self.ask = ask;
        }
        if let Some(why) = why {
            why.clone_into(&mut self.ask.why);
        }
        self.times += 1;
        let key = format!("muse-{}#{}", self.id, self.times);
        let old = std::mem::replace(&mut self.key, key);
        session.again(&old, &self.key, &self.ask);
    }
}
