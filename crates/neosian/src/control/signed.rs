//! What the person's browser signs for remote control, checked here and by nobody's
//! word: their passkey makes a key, that key lets a browser in, and the browser
//! signs each thing it sends (DESIGN §40.59). The host passes these on.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;

use super::sealed::Seal;
use super::switch::Switch;
use crate::chat::crypto::{joined, verify};
use crate::chat::keys::Keyring;
use crate::login::local::State;

pub const LABEL: &str = "neosian remote 1 ";
/// How far the clocks of a browser and this computer may be apart, in seconds. What was
/// signed longer ago is not taken.
const CLOCK: i64 = 300;
/// How long a browser that the person let in may write.
const PASS: i64 = 90 * 86_400;
/// How long after the person turned it on this computer may hear of it.
const YES: i64 = 30 * 86_400;
/// A page follows for ten minutes with one signature.
const VISIT: i64 = 600;
/// A look at the list. Each is good only for a moment, so that nobody can use it again when
/// the page is closed.
const LOOK: u64 = 60;

/// The person's key let this browser in.
#[derive(Clone, Deserialize)]
pub struct By {
    key: String,
    since: i64,
    sign: String,
}

/// Something a browser signed.
#[derive(Clone, Deserialize)]
pub struct Signed {
    at: i64,
    sign: String,
    by: By,
}

/// The person turned remote control on in the web app.
#[derive(Deserialize)]
pub struct Yes {
    at: i64,
    sign: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Holds,
    /// Theirs, but the clock of this computer or of the browser is wrong.
    Clock,
    Refused,
}

/// Whose computer this is, and which.
#[derive(Clone)]
pub struct Place {
    account: String,
    device: String,
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |time| i64::try_from(time.as_secs()).unwrap_or(i64::MAX))
}

fn holds(public: &str, sign: &str, what: &str, parts: &[&str]) -> bool {
    let label = format!("{LABEL}{what}");
    let mut all = vec![label.as_bytes()];
    all.extend(parts.iter().map(|part| part.as_bytes()));
    verify(public, sign, &joined(&all)).is_ok()
}

/// Signed no longer than `longest` ago, as far as clocks can say.
fn recent(at: i64, longest: i64, now: i64) -> bool {
    (now.saturating_sub(longest)..=now.saturating_add(CLOCK)).contains(&at)
}

impl Place {
    /// None for an account without computers of its own, which has no remote control.
    pub fn of(state: &State) -> Option<Self> {
        Some(Self {
            account: state.account.id.clone(),
            device: state.device.as_ref()?.id.clone(),
        })
    }

    /// What an open session and a page seal for each other, in this start of it.
    pub fn seal(&self, own: &Keyring, session: &str, run: &str) -> Seal {
        Seal::of(own, &self.device, session, run)
    }

    /// Whether the person turned it on after the switch was last used here.
    pub fn is_yes(&self, switch: &Switch, yes: &Yes) -> bool {
        let at = yes.at.to_string();
        let parts = [&*self.account, &self.device, &switch.number, &at];
        recent(yes.at, YES, now()) && holds(&switch.signer, &yes.sign, "on", &parts)
    }

    /// Whether a browser that `signer` let in signed this for `parts` of this computer.
    fn signed(
        &self,
        signer: &str,
        given: &Signed,
        longest: i64,
        what: &str,
        parts: &[&str],
    ) -> Verdict {
        let (by, now) = (&given.by, now());
        let let_in = by.since.to_string();
        if !recent(by.since, PASS, now)
            || !holds(signer, &by.sign, "pass", &[&self.account, &by.key, &let_in])
        {
            return Verdict::Refused;
        }
        let at = given.at.to_string();
        let mut all = vec![&*self.account, &*self.device];
        all.extend(parts);
        all.push(&at);
        if !holds(&by.key, &given.sign, what, &all) {
            return Verdict::Refused;
        }
        if recent(given.at, longest, now) {
            Verdict::Holds
        } else {
            Verdict::Clock
        }
    }

    /// One visit of a page, `watch`, that reads along.
    pub fn follows(&self, signer: &str, given: &Signed, session: &str, watch: &str) -> Verdict {
        self.signed(signer, given, VISIT + CLOCK, "follow", &[session, watch])
    }

    /// A page that shows what the agents of this computer do.
    pub fn lists(&self, signer: &str, given: &Signed) -> bool {
        given.at.abs_diff(now()) <= LOOK
            && self.signed(signer, given, CLOCK, "look", &[]) == Verdict::Holds
    }

    /// A prompt, an answer or a stop for the open session.
    pub fn commands(&self, signer: &str, given: &Signed, what: &str, parts: &[&str]) -> Verdict {
        self.signed(signer, given, CLOCK, what, parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::crypto::{random, sign, signing_half};

    struct Person {
        place: Place,
        key: [u8; 32],
        browser: [u8; 32],
    }

    impl Person {
        fn new() -> Self {
            Self {
                place: Place {
                    account: "a".into(),
                    device: "d".into(),
                },
                key: random(),
                browser: random(),
            }
        }

        fn signs(key: &[u8; 32], what: &str, parts: &[&str]) -> String {
            let label = format!("{LABEL}{what}");
            let mut all = vec![label.as_bytes()];
            all.extend(parts.iter().map(|part| part.as_bytes()));
            sign(key, &joined(&all))
        }

        fn given(&self, what: &str, parts: &[&str], at: i64, since: i64) -> Signed {
            let key = signing_half(&self.browser);
            let let_in = since.to_string();
            let at_ = at.to_string();
            let mut all = vec!["a", "d"];
            all.extend(parts);
            all.push(&at_);
            Signed {
                at,
                sign: Self::signs(&self.browser, what, &all),
                by: By {
                    sign: Self::signs(&self.key, "pass", &["a", &key, &let_in]),
                    key,
                    since,
                },
            }
        }

        fn verdict(&self, given: &Signed, parts: &[&str]) -> Verdict {
            let signer = signing_half(&self.key);
            self.place.commands(&signer, given, "prompt", parts)
        }
    }

    #[test]
    fn a_command_holds_for_what_it_was_signed_for() {
        let (ada, now) = (Person::new(), now());
        let parts = ["s", "r", "1", "{}"];
        let given = ada.given("prompt", &parts, now, now - 60);
        assert_eq!(ada.verdict(&given, &parts), Verdict::Holds);
        for other in [
            ["t", "r", "1", "{}"],
            ["s", "q", "1", "{}"],
            ["s", "r", "2", "{}"],
            ["s", "r", "1", "{ }"],
            // The same letters, cut elsewhere.
            ["s", "r1", "", "{}"],
        ] {
            assert_eq!(ada.verdict(&given, &other), Verdict::Refused);
        }
        let answer = ada.given("answer", &parts, now, now - 60);
        assert_eq!(ada.verdict(&answer, &parts), Verdict::Refused);
        let elsewhere = Person {
            place: Place {
                account: "a".into(),
                device: "e".into(),
            },
            ..ada
        };
        assert_eq!(elsewhere.verdict(&given, &parts), Verdict::Refused);
    }

    #[test]
    fn only_a_browser_that_the_person_let_in_counts() {
        let (ada, eve, now) = (Person::new(), Person::new(), now());
        let parts = ["s", "r", "1", "{}"];
        let mut given = eve.given("prompt", &parts, now, now);
        assert_eq!(ada.verdict(&given, &parts), Verdict::Refused);
        // With the pass of another browser.
        given.by = ada.given("prompt", &parts, now, now).by;
        assert_eq!(ada.verdict(&given, &parts), Verdict::Refused);
        for (since, verdict) in [
            (now - PASS + 60, Verdict::Holds),
            (now - PASS - 60, Verdict::Refused),
            (now + CLOCK + 60, Verdict::Refused),
        ] {
            let given = ada.given("prompt", &parts, now, since);
            assert_eq!(ada.verdict(&given, &parts), verdict);
        }
    }

    #[test]
    fn what_is_late_or_early_is_a_matter_of_clocks() {
        let (ada, now) = (Person::new(), now());
        let signer = signing_half(&ada.key);
        for (at, command, visit) in [
            (now, Verdict::Holds, Verdict::Holds),
            (now - CLOCK - 60, Verdict::Clock, Verdict::Holds),
            (now - CLOCK - VISIT - 60, Verdict::Clock, Verdict::Clock),
            (now + CLOCK + 60, Verdict::Clock, Verdict::Clock),
        ] {
            let given = ada.given("prompt", &["s"], at, now);
            assert_eq!(ada.verdict(&given, &["s"]), command);
            let given = ada.given("follow", &["s", "w"], at, now);
            assert_eq!(ada.place.follows(&signer, &given, "s", "w"), visit);
        }
    }

    #[test]
    fn a_look_at_the_list_is_good_for_a_moment() {
        let (ada, now) = (Person::new(), now());
        let signer = signing_half(&ada.key);
        for (at, counts) in [(now, true), (now - 90, false), (now + 90, false)] {
            let given = ada.given("look", &[], at, now);
            assert_eq!(ada.place.lists(&signer, &given), counts);
        }
        let other = ada.given("follow", &[], now, now);
        assert!(!ada.place.lists(&signer, &other));
    }

    #[test]
    fn a_yes_is_for_the_switch_as_it_stood() {
        let (ada, now) = (Person::new(), now());
        let switch = |number: &str| {
            let mut switch = Switch::new(&signing_half(&ada.key), "passkey", "c", false);
            number.clone_into(&mut switch.number);
            switch
        };
        let yes = |at: i64| Yes {
            at,
            sign: Person::signs(&ada.key, "on", &["a", "d", "n", &at.to_string()]),
        };
        assert!(ada.place.is_yes(&switch("n"), &yes(now)));
        assert!(ada.place.is_yes(&switch("n"), &yes(now - YES + 60)));
        assert!(!ada.place.is_yes(&switch("m"), &yes(now)));
        assert!(!ada.place.is_yes(&switch("n"), &yes(now - YES - 60)));
        assert!(!ada.place.is_yes(&switch("n"), &yes(now + CLOCK + 60)));
        assert!(!ada.place.is_yes(&switch("n"), &yes(i64::MIN)));
    }
}
