//! A release is installed only when neosian's own release key signed the list of
//! its files. One key lies in its maintainer's Mac and signs after a finger is
//! put on it, a second one lies offline, and neither was ever on GitHub: who can
//! put files there cannot reach a computer with them.

use super::version::Version;
use crate::store::time::Stamp;
use base64::{Engine, engine::general_purpose::STANDARD};
use ring::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// The list and its signature, one file of the release.
pub const NAME: &str = "neosian-signed.json";
/// What is signed begins with this, so the key can never be made to sign anything else.
const LABEL: &str = "neosian release 1\n";
/// How many lines about what is new are shown.
const MOST: usize = 6;
/// The public halves. Checks of a build put their own in their place, in the file.
pub const KEYS: [&str; 2] = [
    "BKHRjFrDfft1KByDFTMZeRErVYd+kTHv1+FkBbH2qx2XMdKM8aI2LJt4wNYZOsvsYrR6DRMEHsaWIWDYcP/Gr/Y=",
    "BKGUiIp44fSUHCAy4Y6DeTwdgJhI5VS3hL2p/K9BkUEFEkX1a8CkQ3FSk91vAw7xX8iZht8NPbLnDLvXgpa/gfw=",
];

#[derive(Debug)]
pub struct Signed {
    /// When it was signed.
    pub at: Stamp,
    /// What is new in it, in a few short lines.
    pub new: Vec<String>,
    files: BTreeMap<String, String>,
}

impl Signed {
    /// The files of `wanted`, if one of `keys` signed them for this very version.
    pub fn read(raw: &[u8], wanted: &Version, keys: &[&str]) -> Result<Self, String> {
        let broken = || format!("the signature of neosian {wanted} cannot be read");
        let found: Value = serde_json::from_slice(raw).map_err(|_| broken())?;
        let said = found["release"].as_str().ok_or_else(broken)?;
        let signature = found["signature"].as_str().ok_or_else(broken)?;
        let signature = STANDARD.decode(signature).map_err(|_| broken())?;
        let bytes = [LABEL, said].concat();
        let known = keys.iter().filter_map(|key| STANDARD.decode(key).ok());
        let mut known = known.map(|key| UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, key));
        if !known.any(|key| key.verify(bytes.as_bytes(), &signature).is_ok()) {
            return Err(format!(
                "neosian {wanted} is not signed with neosian's release key"
            ));
        }
        let said: Value = serde_json::from_str(said).map_err(|_| broken())?;
        if said["version"].as_str().and_then(Version::parse).as_ref() != Some(wanted) {
            return Err(format!("the signature of neosian {wanted} is for another"));
        }
        let at = said["at"].as_str().and_then(|at| Stamp::parse(at).ok());
        let files = serde_json::from_value(said["files"].clone()).map_err(|_| broken())?;
        let new = said["new"].as_array().into_iter().flatten();
        let new = new.filter_map(Value::as_str).take(MOST).map(str::to_owned);
        Ok(Self {
            at: at.ok_or_else(broken)?,
            new: new.collect(),
            files,
        })
    }

    /// Whether these are the bytes that were signed under this name.
    pub fn holds(&self, name: &str, bytes: &[u8]) -> bool {
        let digest: String = Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        self.files.get(name) == Some(&digest)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use ring::{
        rand::SystemRandom,
        signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair},
    };
    use serde_json::json;

    /// A key of the tests' own, and what it signs.
    pub struct Key(EcdsaKeyPair);

    impl Key {
        pub fn new() -> Self {
            let (kind, random) = (&ECDSA_P256_SHA256_ASN1_SIGNING, SystemRandom::new());
            let made = EcdsaKeyPair::generate_pkcs8(kind, &random).unwrap();
            Self(EcdsaKeyPair::from_pkcs8(kind, made.as_ref(), &random).unwrap())
        }

        pub fn public(&self) -> String {
            STANDARD.encode(self.0.public_key())
        }

        pub fn signs(&self, label: &str, said: &str) -> Vec<u8> {
            let bytes = [label, said].concat();
            let made = self.0.sign(&SystemRandom::new(), bytes.as_bytes()).unwrap();
            json!({"release": said, "signature": STANDARD.encode(made)})
                .to_string()
                .into_bytes()
        }

        /// The signed list of a release with these files.
        pub fn release(&self, version: &str, at: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
            let files: BTreeMap<_, _> = files
                .iter()
                .map(|(name, bytes)| (*name, format!("{:x}", HexOf(bytes))))
                .collect();
            let new = [
                "Login asks nothing any more.",
                "Run neosian doctor now and then.",
            ];
            let said = json!({"version": version, "at": at, "files": files, "new": new});
            self.signs(LABEL, &said.to_string())
        }
    }

    struct HexOf<'a>(&'a [u8]);

    impl std::fmt::LowerHex for HexOf<'_> {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            Sha256::digest(self.0)
                .iter()
                .try_for_each(|byte| write!(f, "{byte:02x}"))
        }
    }

    const AT: &str = "2026-12-31T12:00:00Z";

    #[test]
    fn only_a_list_that_one_of_the_two_keys_signed_counts() {
        let (first, second, foreign) = (Key::new(), Key::new(), Key::new());
        let keys = [first.public(), second.public()];
        let keys = [keys[0].as_str(), keys[1].as_str()];
        let wanted = Version::parse("3.15.1").unwrap();
        let files: [(&str, &[u8]); 1] = [("a.tar.xz", b"program")];
        for key in [&first, &second] {
            let raw = key.release("3.15.1", AT, &files);
            let signed = Signed::read(&raw, &wanted, &keys).unwrap();
            assert_eq!(signed.at, Stamp::parse(AT).unwrap());
            assert!(signed.holds("a.tar.xz", b"program"));
            assert!(!signed.holds("a.tar.xz", b"another program"));
            assert!(!signed.holds("b.tar.xz", b"program"));
        }
        let refused = |raw: &[u8]| Signed::read(raw, &wanted, &keys).unwrap_err();
        let by_another = foreign.release("3.15.1", AT, &files);
        assert!(refused(&by_another).contains("is not signed"));
        // An old release under a new name.
        assert!(refused(&first.release("3.15.0", AT, &files)).contains("for another"));
        // Words that the same key signed for something else.
        assert!(refused(&first.signs("another thing\n", "{}")).contains("is not signed"));
        let mut changed: Value =
            serde_json::from_slice(&first.release("3.15.1", AT, &files)).unwrap();
        let more = changed["release"].as_str().unwrap().replace('}', " }");
        changed["release"] = json!(more);
        assert!(refused(changed.to_string().as_bytes()).contains("is not signed"));
        for raw in ["", "{}", r#"{"release":"{}","signature":"no"}"#] {
            assert!(refused(raw.as_bytes()).contains("cannot be read"));
        }
        assert!(refused(&first.signs(LABEL, r#"{"version":"3.15.1"}"#)).contains("cannot be read"));
        // Without keys of its own a build takes nothing.
        let raw = first.release("3.15.1", AT, &files);
        assert!(Signed::read(&raw, &wanted, &KEYS).is_err());
    }

    #[test]
    fn a_release_knows_the_real_keys() {
        // A release with keys that nobody has could never be updated.
        assert_ne!(KEYS[0], KEYS[1]);
        assert!(KEYS.iter().all(|key| !key.contains("AAAAAAAAAAAAAAAA")));
    }
}
