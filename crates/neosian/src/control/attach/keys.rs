//! The person's keys, for as long as a session is connected. What goes out is sealed with
//! them and what a page sends was: the host only passes it on.

use std::rc::Rc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::super::sealed::Seal;
use super::super::signed::Place;
use super::super::words::why;
use super::page::Command;
use super::{Attached, End};
use crate::chat::host::Fail;
use crate::chat::keys::Keyring;
use crate::chat::machine;

/// The person changes their keys when they remove a computer. That one is not to read for
/// longer than this what another one seals.
const ANEW: Duration = Duration::from_secs(600);
/// How soon they are asked for again, when a page has newer ones.
const SOON: Duration = Duration::from_secs(10);

pub(super) struct Keys {
    own: Keyring,
    at: Instant,
    seal: Option<Rc<Seal>>,
}

impl Attached<'_> {
    fn fetch_keys(&mut self, seconds: u64) -> Result<(), Fail> {
        if let Some(keys) = &mut self.keys {
            keys.at = Instant::now();
        }
        let own = machine::signed_in(self.home, seconds)?.keyring(self.home)?;
        self.keys = Some(Keys {
            own,
            at: Instant::now(),
            seal: None,
        });
        Ok(())
    }

    /// Without the person's keys nothing may leave this computer. Says why it ends then.
    pub(super) fn needs_keys(&mut self) -> Option<End> {
        match self.fetch_keys(15) {
            Ok(()) => None,
            Err(
                Fail::Unreachable
                | Fail::Refused {
                    status: 429 | 500..,
                    ..
                },
            ) => Some(End::Again),
            Err(fail) => Some(End::Stopped(why(&fail))),
        }
    }

    /// Look now and then whether the keys have changed. If nobody answers, the next look may.
    pub(super) fn look_at_keys(&mut self) {
        if self
            .keys
            .as_ref()
            .is_some_and(|keys| keys.at.elapsed() > ANEW)
        {
            let _ = self.fetch_keys(5);
        }
    }

    /// What seals and opens for this start of the session.
    pub(super) fn seal(&mut self, place: &Place) -> Option<Rc<Seal>> {
        let (run, keys) = (&self.kept.run, self.keys.as_mut()?);
        if keys.seal.as_ref().is_none_or(|seal| seal.run != *run) {
            keys.seal = Some(Rc::new(place.seal(&keys.own, &self.name, run)));
        }
        keys.seal.clone()
    }

    /// What the list shows of the session, with the words in it sealed.
    pub(super) fn sealed(&mut self, place: &Place, kind: &str) -> Option<Value> {
        let seal = self.seal(place)?;
        let mut frame = self.shown.clone();
        frame["type"] = json!(kind);
        let about = frame["about"].as_str().unwrap_or_default();
        frame["about"] = json!(seal.close("about", &[], about.as_bytes()));
        if let Some(doing) = &self.doing {
            frame["doing"] = json!(seal.close("doing", &[], doing.as_bytes()));
        }
        Some(frame)
    }

    /// What the page sealed for the command `what`. It hears of one that does not open.
    pub(super) fn opened(&mut self, place: &Place, what: &str, sent: &Command) -> Option<String> {
        let text = self.unsealed(place, what, sent);
        if text.is_none() {
            self.refuse(&sent.id, "keys");
        }
        text
    }

    /// The page may have newer keys than are known here.
    fn unsealed(&mut self, place: &Place, what: &str, sent: &Command) -> Option<String> {
        let open = |seal: Rc<Seal>| seal.open(what, &[&sent.id], &sent.body);
        if let Some(text) = self.seal(place).and_then(open) {
            return Some(text);
        }
        if self
            .keys
            .as_ref()
            .is_some_and(|keys| keys.at.elapsed() < SOON)
        {
            return None;
        }
        self.fetch_keys(5).ok()?;
        self.seal(place).and_then(open)
    }
}
