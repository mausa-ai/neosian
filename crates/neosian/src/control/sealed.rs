//! What the host passes on between an open session and a page, sealed with keys it does
//! not have (DESIGN §40.59). Both ends work them out of the person's own keys, anew for
//! each start of each session, so what was sealed for one opens in no other.

use hkdf::Hkdf;
use sha2::Sha256;

use super::signed::LABEL;
use crate::chat::crypto::{Key, joined, open_blob, seal_blob};
use crate::chat::keys::Keyring;

/// How long a text is once it is sealed: its nonce and its tag, and all of it as base64.
pub fn length(plain: usize) -> usize {
    ((plain + 28) * 4).div_ceil(3)
}

fn named(what: &str, parts: &[&str]) -> Vec<u8> {
    let label = format!("{LABEL}{what}");
    let mut all = vec![label.as_bytes()];
    all.extend(parts.iter().map(|part| part.as_bytes()));
    joined(&all)
}

/// The keys of one start of one open session, those of the person's newest keys first.
pub struct Seal {
    pub run: String,
    keys: Vec<Key>,
}

impl Seal {
    /// `session` as the host names it, on the computer `device`.
    pub fn of(own: &Keyring, device: &str, session: &str, run: &str) -> Self {
        let info = named("seal", &[&own.account, device, session, run]);
        let key = |seed: &Key| {
            let mut out = [0; 32];
            Hkdf::<Sha256>::new(None, seed)
                .expand(&info, &mut out)
                .expect("32 bytes is a valid length");
            out
        };
        Self {
            run: run.into(),
            keys: own.newest_first().map(key).collect(),
        }
    }

    /// Seal `plain` as `what`, such as an event, and as the one that `parts` name.
    pub fn close(&self, what: &str, parts: &[&str], plain: &[u8]) -> String {
        seal_blob(&self.keys[0], &named(what, parts), plain)
    }

    /// What a page sealed. It may not have heard of the newest keys yet.
    pub fn open(&self, what: &str, parts: &[&str], sealed: &str) -> Option<String> {
        String::from_utf8(self.bytes(what, parts, sealed)?).ok()
    }

    fn bytes(&self, what: &str, parts: &[&str], sealed: &str) -> Option<Vec<u8>> {
        let place = named(what, parts);
        let open = |key| open_blob(key, sealed, &place).ok();
        self.keys.iter().find_map(open)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::{Seal, length};
    use crate::chat::crypto::b64;
    use crate::chat::keys::Keyring;

    /// Made by another program. The page reads the same file in its tests.
    const EXAMPLE: &str = include_str!("sealed.json");

    fn own(seeds: &[u8]) -> Keyring {
        let seeds: Vec<_> = seeds.iter().map(|one| b64(&[*one; 32])).collect();
        Keyring::of("ada", 1, &seeds).unwrap()
    }

    #[test]
    fn what_is_sealed_opens_for_the_same_person_session_and_place_only() {
        let seal = Seal::of(&own(&[1]), "d", "s", "r");
        let sealed = seal.close("event", &["7"], "häuser".as_bytes());
        assert_eq!(sealed.len(), length("häuser".len()));
        assert_eq!(seal.open("event", &["7"], &sealed).unwrap(), "häuser");
        assert!(!sealed.starts_with('{'));
        for (what, part) in [("event", "8"), ("about", "7"), ("event", "")] {
            assert_eq!(seal.open(what, &[part], &sealed), None);
        }
        for (seed, device, session, run) in [
            (2, "d", "s", "r"),
            (1, "e", "s", "r"),
            (1, "d", "t", "r"),
            (1, "d", "s", "q"),
        ] {
            let other = Seal::of(&own(&[seed]), device, session, run);
            assert_eq!(other.open("event", &["7"], &sealed), None);
        }
        assert_eq!(seal.open("event", &["7"], r#"{"text":"plain"}"#), None);
    }

    #[test]
    fn what_another_program_sealed_opens() {
        let all: Value = serde_json::from_str(EXAMPLE).unwrap();
        let text = |one: &Value| one.as_str().unwrap().to_owned();
        let texts = |one: &Value| -> Vec<_> { one.as_array().unwrap().iter().map(text).collect() };
        let own = Keyring::of(&text(&all["account"]), 1, &texts(&all["seeds"])).unwrap();
        let [device, session, run] = ["device", "session", "run"].map(|name| text(&all[name]));
        let seal = Seal::of(&own, &device, &session, &run);
        for one in all["sealed"].as_array().unwrap() {
            let (what, parts) = (text(&one["what"]), texts(&one["parts"]));
            let parts: Vec<_> = parts.iter().map(String::as_str).collect();
            let plain = seal.bytes(&what, &parts, &text(&one["sealed"])).unwrap();
            assert_eq!(b64(&plain), text(&one["plain"]), "{what}");
        }
    }

    #[test]
    fn after_a_change_of_keys_a_removed_computer_reads_nothing_new() {
        let (removed, stays) = (own(&[1]), own(&[1, 2]));
        let (old, new) = (
            Seal::of(&removed, "d", "s", "r"),
            Seal::of(&stays, "d", "s", "r"),
        );
        // A page that has not heard of it is understood.
        let before = old.close("prompt", &["1"], b"go");
        assert_eq!(new.open("prompt", &["1"], &before).unwrap(), "go");
        let after = new.close("event", &["1"], b"secret");
        assert_eq!(old.open("event", &["1"], &after), None);
    }
}
