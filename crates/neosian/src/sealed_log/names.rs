//! The names of projects, which the host of an account with full encryption does not know
//! (DESIGN §40.60). A name is sealed the same way each time, so that the host can tell
//! whether two are the same, and nothing else.

use std::path::Path;

use crate::chat::crypto::{Key, b64, decrypt, encrypt, expand, joined, unb64};
use crate::login::local::State;

/// What a sealed name begins with. A plain one has no dot.
const SEALED: &str = "s1.";
/// Every name is as long as the longest one.
const LONGEST: usize = 64;
const NONCE: usize = 12;

/// The key of the names, which the index says once.
#[derive(Clone, PartialEq, Eq)]
pub struct Names(Key);

fn info(what: &str, of: &[&[u8]]) -> Vec<u8> {
    let label = format!("neosian log 1 names {what}");
    joined(&[&[label.as_bytes()], of].concat())
}

impl Names {
    pub fn new(key: Key) -> Self {
        Self(key)
    }

    fn key(&self) -> Key {
        expand(&self.0, &info("key", &[]))
    }

    /// Nothing for a name that no directory has.
    pub fn seal(&self, name: &str) -> Option<String> {
        let mut plain = name.as_bytes().to_vec();
        if plain.is_empty() || plain.len() > LONGEST || plain.contains(&0) {
            return None;
        }
        let nonce = expand(&self.0, &info("nonce", &[&plain]));
        let nonce: [u8; NONCE] = nonce[..NONCE].try_into().expect("it is longer");
        plain.resize(LONGEST, 0);
        let sealed = encrypt(&self.key(), nonce, &info("project", &[]), &plain);
        let mut out = nonce.to_vec();
        out.extend(sealed);
        Some(format!("{SEALED}{}", b64(&out)))
    }

    pub fn open(&self, sealed: &str) -> Option<String> {
        let bytes = unb64(sealed.strip_prefix(SEALED)?).ok()?;
        let (nonce, sealed) = bytes.split_at_checked(NONCE)?;
        let aad = info("project", &[]);
        let plain = decrypt(&self.key(), nonce, &aad, sealed).ok()?;
        let length = plain.iter().position(|one| *one == 0);
        let name = &plain[..length.unwrap_or(plain.len())];
        String::from_utf8(name.to_vec()).ok()
    }

    /// The fingerprint of a repository, in the form that the host has for it. A plain one
    /// can be guessed by whoever knows the address.
    pub fn fingerprint(&self, plain: &str) -> String {
        let mixed = expand(&self.0, &info("repository", &[plain.as_bytes()]));
        let hex: String = mixed.iter().map(|one| format!("{one:02x}")).collect();
        format!("sha256:{hex}")
    }
}

/// How the host hears of a project.
#[derive(Clone, Default)]
pub enum Told {
    #[default]
    AsItIs,
    Sealed(Names),
    /// This computer does not know the key of the names yet.
    NotAtAll,
}

impl Told {
    /// As the account of this login has it.
    pub fn to(home: &Path, login: &State) -> Self {
        Self::of(home, &login.account.id, login.logs_endpoint.is_some())
    }

    pub fn of(home: &Path, account: &str, is_sealed: bool) -> Self {
        if !is_sealed {
            return Self::AsItIs;
        }
        let book = super::index::Book::open(&super::wire::folder(home, account));
        let names = book.ok().and_then(|book| book.names());
        names.map_or(Self::NotAtAll, Self::Sealed)
    }

    pub fn say(&self, name: &str) -> Option<String> {
        match self {
            Self::AsItIs => Some(name.into()),
            Self::Sealed(names) => names.seal(name),
            Self::NotAtAll => None,
        }
    }

    /// The fingerprint of a repository, as the host has it.
    pub fn fingerprint(&self, plain: String) -> Option<String> {
        match self {
            Self::AsItIs => Some(plain),
            Self::Sealed(names) => Some(names.fingerprint(&plain)),
            Self::NotAtAll => None,
        }
    }

    /// The name that the host gives back.
    pub fn hear(&self, name: String) -> Option<String> {
        match self {
            Self::AsItIs => Some(name),
            Self::Sealed(names) => names.open(&name),
            Self::NotAtAll => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Names, Told};

    #[test]
    fn a_name_is_the_same_each_time_and_says_nothing() {
        let (names, others) = (Names::new([7; 32]), Names::new([8; 32]));
        let shop = names.seal("shop").unwrap();
        assert_eq!(names.seal("shop").unwrap(), shop);
        assert_ne!(others.seal("shop").unwrap(), shop);
        let long = names.seal(&"a".repeat(64)).unwrap();
        assert_eq!((shop.len(), long.len()), (126, 126));
        assert_eq!(names.open(&shop).as_deref(), Some("shop"));
        assert_eq!(names.open(&long), Some("a".repeat(64)));
        assert_eq!(others.open(&shop), None);
        for wrong in ["shop", "s1.", "s1.abc", &shop[..125]] {
            assert_eq!(names.open(wrong), None);
        }
        for wrong in ["", &"a".repeat(65), "a\0b"] {
            assert_eq!(names.seal(wrong), None);
        }
    }

    #[test]
    fn a_fingerprint_keeps_its_form() {
        let plain = format!("sha256:{}", "a".repeat(64));
        let mixed = Names::new([7; 32]).fingerprint(&plain);
        assert_ne!(mixed, plain);
        assert_eq!(mixed.len(), plain.len());
        assert_eq!(mixed, Names::new([7; 32]).fingerprint(&plain));
        assert_ne!(mixed, Names::new([8; 32]).fingerprint(&plain));
    }

    #[test]
    fn the_host_hears_a_name_only_as_it_may() {
        let sealed = Told::Sealed(Names::new([7; 32]));
        let said = sealed.say("shop").unwrap();
        assert!(!said.contains("shop"));
        assert_eq!(sealed.hear(said).as_deref(), Some("shop"));
        assert_eq!(sealed.hear("shop".into()), None);
        assert_eq!(Told::AsItIs.say("shop").as_deref(), Some("shop"));
        assert_eq!(Told::NotAtAll.say("shop"), None);
    }
}
