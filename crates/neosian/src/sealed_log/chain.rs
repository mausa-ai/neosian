//! Reading a log from the host without believing it (DESIGN §40.60): the numbers go on
//! without a gap, each body is the one that was sent, and where the order matters each
//! entry names the one before it.

use super::entry::{Kind, Place, key_number, open};
use super::said::{Change, Said, Unread, hash};
use crate::chat::crypto::Key;

/// An entry as the host gives it.
pub struct Given {
    pub number: u64,
    pub id: String,
    pub hash: String,
    pub body: Vec<u8>,
}

/// Why a log is not read any further.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// This computer does not have the key yet.
    Key(u32),
    /// A newer neosian wrote it.
    Newer,
    /// Something was left out, changed, or put where it does not belong.
    Wrong,
}

impl From<Unread> for Stop {
    fn from(unread: Unread) -> Self {
        match unread {
            Unread::Newer => Self::Newer,
            Unread::Broken => Self::Wrong,
        }
    }
}

/// How far a log was read: the newest number, and the hash of that entry.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct At {
    pub number: u64,
    pub hash: Option<String>,
}

pub struct Log<'a> {
    pub kind: Kind,
    pub account: &'a str,
    pub id: &'a str,
}

impl Log<'_> {
    pub fn place<'a>(&'a self, id: &'a str, number: u64) -> Place<'a> {
        Place {
            kind: self.kind,
            account: self.account,
            log: self.id,
            id,
            number: self.is_ordered().then_some(number),
        }
    }

    /// Whether each entry is written after one certain other.
    pub fn is_ordered(&self) -> bool {
        self.kind != Kind::History
    }

    /// What the entry after `at` says. `at` goes on only if everything about it is right.
    pub fn next<C: Change>(
        &self,
        at: &mut At,
        given: &Given,
        key_of: impl Fn(u32) -> Option<Key>,
    ) -> Result<Said<C>, Stop> {
        if given.number != at.number + 1 {
            return Err(Stop::Wrong);
        }
        let number = key_number(&given.body).map_err(|_| Stop::Wrong)?;
        let key = key_of(number).ok_or(Stop::Key(number))?;
        let place = self.place(&given.id, given.number);
        let text = open(&key, &place, &given.body).map_err(|_| Stop::Wrong)?;
        let said = Said::<C>::read(&text)?;
        // Of an erased one only the hash is left, and the next entry vouches for it.
        let is_sent = said.erased || hash(&given.body) == given.hash;
        let is_next = !self.is_ordered() || said.before == at.hash;
        if !is_sent || !is_next {
            return Err(Stop::Wrong);
        }
        *at = At {
            number: given.number,
            hash: Some(given.hash.clone()),
        };
        Ok(said)
    }
}
