//! The host's chat routes, over the machine's credential.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::words::{fill, refusal, say};
use crate::login::host;
use crate::sealed_log::names::Told;

/// Why something was not done. Its text is for an agent or a person.
#[derive(Debug, PartialEq, Eq)]
pub enum Fail {
    /// The request never got an answer: it may or may not have been applied.
    Unreachable,
    /// The host answered no, with its code.
    Refused {
        status: u16,
        code: String,
    },
    Said(String),
}

pub type Result<T> = std::result::Result<T, Fail>;

impl Fail {
    pub fn said(key: &str) -> Self {
        Self::Said(say(key))
    }

    pub fn code(&self) -> &str {
        match self {
            Self::Refused { code, .. } => code,
            _ => "",
        }
    }

    pub fn text(&self) -> String {
        match self {
            Self::Unreachable => say("unreachable"),
            Self::Said(text) => text.clone(),
            Self::Refused { status: 401, .. } => say("needs_login"),
            Self::Refused { status, code } => refusal(code).unwrap_or_else(|| {
                let status = status.to_string();
                fill("refused", &[("status", &status), ("code", code)])
            }),
        }
    }
}

pub struct Host {
    agent: ureq::Agent,
    pub endpoint: String,
    pub token: String,
    /// How it hears of this computer's projects.
    pub names: Told,
}

#[derive(Deserialize)]
struct Problem {
    #[serde(default)]
    code: String,
}

impl Host {
    pub fn new(endpoint: &str, token: String, seconds: u64) -> Result<Self> {
        Ok(Self {
            agent: host::agent(seconds).map_err(Fail::Said)?,
            endpoint: endpoint.trim_end_matches('/').into(),
            token,
            names: Told::default(),
        })
    }

    /// The same host with this credential.
    pub fn with(&self, token: String) -> Self {
        Self {
            agent: self.agent.clone(),
            endpoint: self.endpoint.clone(),
            token,
            names: self.names.clone(),
        }
    }

    fn at(&self, path: &str) -> String {
        match path {
            "" => self.endpoint.clone(),
            path => format!("{}/{path}", self.endpoint),
        }
    }

    pub fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let request = self
            .agent
            .get(self.at(path))
            .header("Authorization", format!("Bearer {}", self.token));
        Self::answer(request.call())
    }

    pub fn post<T: DeserializeOwned>(&self, path: &str, body: &Value) -> Result<T> {
        let request = self
            .agent
            .post(self.at(path))
            .header("Authorization", format!("Bearer {}", self.token));
        Self::answer(request.send_json(body))
    }

    pub fn put<T: DeserializeOwned>(&self, path: &str, body: &Value) -> Result<T> {
        let request = self
            .agent
            .put(self.at(path))
            .header("Authorization", format!("Bearer {}", self.token));
        Self::answer(request.send_json(body))
    }

    /// Store something the host cannot read.
    pub fn put_bytes(&self, path: &str, data: &[u8]) -> Result<()> {
        let request = self
            .agent
            .put(self.at(path))
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Content-Type", "application/octet-stream");
        Self::answer::<()>(request.send(data))
    }

    /// Get it back, if it is not longer than `most`.
    pub fn get_bytes(&self, path: &str, most: u64) -> Result<Vec<u8>> {
        let request = self
            .agent
            .get(self.at(path))
            .header("Authorization", format!("Bearer {}", self.token));
        let mut response = request.call().map_err(|_| Fail::Unreachable)?;
        if !response.status().is_success() {
            return Self::answer(Ok(response));
        }
        // The reader takes a body that ends at its limit for one that goes on.
        let body = response.body_mut().with_config().limit(most + 1);
        let data = body.read_to_vec().map_err(|_| Fail::Unreachable)?;
        let fits = data.len() as u64 <= most;
        fits.then_some(data).ok_or(Fail::Unreachable)
    }

    pub fn delete(&self, path: &str) -> Result<()> {
        let request = self
            .agent
            .delete(self.at(path))
            .header("Authorization", format!("Bearer {}", self.token));
        Self::answer::<()>(request.call())
    }

    fn answer<T: DeserializeOwned>(
        answered: std::result::Result<host::Response, ureq::Error>,
    ) -> Result<T> {
        let mut response = answered.map_err(|_| Fail::Unreachable)?;
        let status = response.status();
        if status == 204 {
            return serde_json::from_value(Value::Null).map_err(|_| Fail::Unreachable);
        }
        if status.is_success() {
            return host::body(&mut response).map_err(|_| Fail::Unreachable);
        }
        let problem = host::body::<Problem>(&mut response).ok();
        let code = problem.map(|problem| problem.code).unwrap_or_default();
        Err(Fail::Refused {
            status: status.as_u16(),
            // Shown to agents, so only what a code can be.
            code: code
                .chars()
                .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                .take(64)
                .collect(),
        })
    }
}
