//! What an entry says (DESIGN §40.60). Every computer of a person applies the same entries
//! in the same order, so one that it does not know stops it: left out, it would give this
//! computer other documents than the rest.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::dates::{Heard, heard};
use crate::chat::crypto::{b64, sha256};
use crate::store::time::Stamp;

const VERSION: u64 = 1;

/// What the entries of one kind of log do.
pub trait Change: Serialize + DeserializeOwned {
    /// The words that this neosian understands there.
    const DO: &[&str];

    /// What the host may know of it.
    fn heard(&self) -> Heard {
        Heard::new()
    }
}

impl Change for IndexChange {
    const DO: &[&str] = &["project", "key", "end", "names"];
}

impl Change for MemoryChange {
    const DO: &[&str] = &["write", "rename", "delete", "erase"];

    fn heard(&self) -> Heard {
        heard(self)
    }
}

impl Change for HistoryChange {
    const DO: &[&str] = &["part", "gone", "erase"];
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase", deny_unknown_fields)]
pub enum IndexChange {
    /// A project, or its new name or logs.
    Project {
        project: String,
        name: String,
        memory: String,
        /// Nobody's own documents have a history.
        history: Option<String>,
        /// The plain fingerprint of its repository. The host has another one (`Names`), and
        /// needs this one again when the person goes back to Standard.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        repository: Option<String>,
    },
    Key {
        log: String,
        number: u32,
        key: String,
    },
    End {
        project: String,
    },
    /// The key of the names of projects. The first one counts.
    Names {
        key: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase", deny_unknown_fields)]
pub enum MemoryChange {
    /// Without `content` its text was erased.
    Write {
        path: String,
        version: u64,
        content: Option<String>,
    },
    /// With the text, so that each path has its own and one can be erased without the other.
    Rename {
        from: String,
        to: String,
        version: u64,
        content: Option<String>,
    },
    Delete {
        path: String,
        version: u64,
    },
    Erase {
        path: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase", deny_unknown_fields)]
pub enum HistoryChange {
    /// A part of a turn as a server takes it, also its end or that it was given up. The
    /// end says which `turn` it made.
    Part {
        conversation: String,
        part: Part,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn: Option<u64>,
    },
    /// A part of a turn that was erased. The turn's end still says that there was one.
    Gone { conversation: String },
    /// Without `turns` it is the whole conversation, as it is at this place of the log.
    Erase {
        conversation: String,
        turns: Option<Vec<u64>>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub draft: String,
    /// In the shape of a record of `conversation/write_records`.
    pub records: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub seal: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub discard: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Said<C> {
    /// By the clock of the computer that wrote it.
    pub at: Stamp,
    pub by: String,
    /// The hash of the entry before. The first has none.
    pub before: Option<String>,
    /// It took the place of the entry that had the text.
    pub erased: bool,
    pub change: C,
}

impl MemoryChange {
    /// The version that it makes, where it makes one.
    pub fn version(&self) -> Option<u64> {
        match self {
            Self::Write { version, .. }
            | Self::Rename { version, .. }
            | Self::Delete { version, .. } => Some(*version),
            Self::Erase { .. } => None,
        }
    }

    /// Take out its text if it is one of `of`. Whether there was any.
    pub fn forget(&mut self, of: &str) -> bool {
        match self {
            Self::Write { path, content, .. }
            | Self::Rename {
                to: path, content, ..
            } if path == of => content.take().is_some(),
            _ => false,
        }
    }

    pub fn content(&self) -> Option<&String> {
        match self {
            Self::Write { content, .. } | Self::Rename { content, .. } => content.as_ref(),
            _ => None,
        }
    }

    pub fn makes(&mut self, made: u64) {
        match self {
            Self::Write { version, .. }
            | Self::Rename { version, .. }
            | Self::Delete { version, .. } => *version = made,
            Self::Erase { .. } => {}
        }
    }
}

impl HistoryChange {
    /// What is left of a part without its text: of the end of a turn, that there was one.
    pub fn forget(&mut self, is_end: bool) {
        let Self::Part {
            conversation, part, ..
        } = self
        else {
            return;
        };
        if is_end {
            part.turn_bytes = None;
            part.records = vec![json!({
                "seq": 0, "message": 0, "role": "user", "kind": "prompt",
                "content": "text", "chunk": 0, "size": 0, "text": "",
            })];
        } else {
            let conversation = std::mem::take(conversation);
            *self = Self::Gone { conversation };
        }
    }
}

/// Why an entry cannot be applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// A newer neosian wrote it.
    Newer,
    Broken,
}

/// As `hash` stands in the answers of the host and in the next entry.
pub fn hash(body: &[u8]) -> String {
    b64(&sha256(body))
}

impl<C: Change> Said<C> {
    pub fn text(&self) -> String {
        let mut all = serde_json::to_value(&self.change).expect("a change is plain data");
        let fields = all.as_object_mut().expect("a change has a name");
        fields.insert("v".into(), VERSION.into());
        fields.insert("at".into(), self.at.z().into());
        fields.insert("by".into(), self.by.clone().into());
        if let Some(before) = &self.before {
            fields.insert("before".into(), before.clone().into());
        }
        if self.erased {
            fields.insert("erased".into(), true.into());
        }
        all.to_string()
    }

    pub fn read(text: &str) -> Result<Self, Unread> {
        let mut all: Value = serde_json::from_str(text).map_err(|_| Unread::Broken)?;
        let fields = all.as_object_mut().ok_or(Unread::Broken)?;
        if fields.remove("v").and_then(|one| one.as_u64()) != Some(VERSION) {
            return Err(Unread::Newer);
        }
        let word = fields.get("do").and_then(Value::as_str);
        if !C::DO.contains(&word.ok_or(Unread::Broken)?) {
            return Err(Unread::Newer);
        }
        let erased = match fields.remove("erased") {
            None => false,
            Some(Value::Bool(true)) => true,
            Some(_) => return Err(Unread::Broken),
        };
        let mut text = |key: &str| match fields.remove(key) {
            Some(Value::String(one)) => Ok(Some(one)),
            None => Ok(None),
            _ => Err(Unread::Broken),
        };
        let at = text("at")?.ok_or(Unread::Broken)?;
        Ok(Self {
            at: Stamp::parse(&at).map_err(|_| Unread::Broken)?,
            by: text("by")?.ok_or(Unread::Broken)?,
            before: text("before")?,
            erased,
            change: serde_json::from_value(all).map_err(|_| Unread::Broken)?,
        })
    }
}
