//! A person's keys: the keyring this machine opens, and the public halves
//! that follow from it. Every seed is one generation; a removed machine
//! holds none of the later ones.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::crypto::{
    self, Key, Refused, Result, b64, derive, hpke_open, key, labelled, public_half,
};

/// One generation of a person's public keys, signed by the one before it.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Bundle {
    pub account: String,
    pub generation: u64,
    pub encrypt: String,
    pub sign: String,
    pub previous: Option<String>,
}

/// This machine as something a keyring can be sealed to.
pub struct Holder {
    private: Key,
    pub public: String,
    /// What the server never sees and a sealed keyring has to contain:
    /// anyone can seal to a public key, only the person's browser knows this.
    pub proof: String,
}

impl Holder {
    pub fn of(secret: &Key) -> Self {
        let private = derive(secret, "holder");
        Self {
            public: public_half(&private),
            private,
            proof: b64(&derive(secret, "holder proof")),
        }
    }
}

#[derive(Deserialize)]
struct Sealed {
    v: u32,
    account: String,
    first: u64,
    seeds: Vec<String>,
    proof: String,
    #[serde(default)]
    remote: Option<Remote>,
}

/// What the person's browser gives beside the keys to a computer that asked for it: how
/// it knows that something came from their page.
#[derive(Clone, Debug, Deserialize)]
pub struct Remote {
    /// The word this computer made for the one link. A roster keeps the proof, so another
    /// machine of the person could know that one, but never this.
    pub(super) once: String,
    /// The public half of the person's key, and the passkey it comes from.
    pub signer: String,
    pub passkey: String,
    pub on: bool,
}

#[derive(Debug)]
pub struct Keyring {
    pub account: String,
    pub(super) remote: Option<Remote>,
    /// The generation of the oldest seed: later than 1 after starting over.
    first: u64,
    seeds: Vec<Key>,
}

impl Keyring {
    pub fn open(account: &str, holder: &Holder, sealed: &str) -> Result<Self> {
        let info = labelled("keyring", &[account.as_bytes(), holder.public.as_bytes()]);
        let plain = hpke_open(&holder.private, &info, sealed)?;
        let found: Sealed = serde_json::from_slice(&plain).map_err(|_| Refused)?;
        if found.v != 1
            || found.account != account
            || found.proof != holder.proof
            || found.first == 0
            || found.seeds.is_empty()
        {
            return Err(Refused);
        }
        let mut opened = Self::of(account, found.first, &found.seeds)?;
        opened.remote = found.remote;
        Ok(opened)
    }

    pub fn of(account: &str, first: u64, seeds: &[String]) -> Result<Self> {
        Ok(Self {
            account: account.into(),
            remote: None,
            first,
            seeds: seeds.iter().map(|seed| key(seed)).collect::<Result<_>>()?,
        })
    }

    pub fn generation(&self) -> u64 {
        self.first + self.seeds.len() as u64 - 1
    }

    /// The seeds by the generations they belong to.
    pub fn generations(&self) -> impl Iterator<Item = (u64, &Key)> {
        (self.first..).zip(&self.seeds)
    }

    pub fn newest_first(&self) -> impl Iterator<Item = &Key> {
        self.seeds.iter().rev()
    }

    fn seed(&self, generation: u64) -> Result<&Key> {
        generation
            .checked_sub(self.first)
            .and_then(|at| self.seeds.get(usize::try_from(at).ok()?))
            .ok_or(Refused)
    }

    pub fn sign(&self, generation: u64, data: &[u8]) -> Result<String> {
        Ok(crypto::sign(&derive(self.seed(generation)?, "sign"), data))
    }

    pub fn bundle(&self, generation: u64) -> Result<Bundle> {
        let seed = self.seed(generation)?;
        let mut bundle = Bundle {
            account: self.account.clone(),
            generation,
            encrypt: public_half(&derive(seed, "encrypt")),
            sign: crypto::signing_half(&derive(seed, "sign")),
            previous: None,
        };
        if generation > self.first {
            bundle.previous = Some(self.sign(generation - 1, &succession(&bundle))?);
        }
        Ok(bundle)
    }

    /// The keys new messages are written with.
    pub fn current(&self) -> Bundle {
        self.bundle(self.generation())
            .expect("a keyring holds its newest seed")
    }

    pub fn unwrap(&self, generation: u64, info: &[u8], sealed: &str) -> Result<Vec<u8>> {
        hpke_open(&derive(self.seed(generation)?, "encrypt"), info, sealed)
    }

    /// Encrypt something for this person alone, for [`Keyring::open_own`].
    pub fn seal_own(&self, label: &str, ids: &[&str], value: &Value) -> String {
        let mut parts = vec![self.account.as_bytes()];
        parts.extend(ids.iter().map(|id| id.as_bytes()));
        let seed = self.seeds.last().expect("a keyring holds a seed");
        let plain = value.to_string();
        crypto::seal_blob(
            &derive(seed, "self"),
            &labelled(label, &parts),
            plain.as_bytes(),
        )
    }

    /// Bytes that every machine of this person gets for the same names, and
    /// that say nothing to anyone else.
    pub fn own_seed(&self, label: &str, names: &[&str]) -> Key {
        let mut parts = vec![derive(&self.seeds[0], "self").to_vec()];
        parts.extend(names.iter().map(|name| name.as_bytes().to_vec()));
        let parts: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
        crypto::sha256(&labelled(label, &parts))
    }

    /// Something the person's own browser encrypted for them alone. An older
    /// seed may be the one that opens it.
    pub fn open_own(&self, label: &str, ids: &[&str], blob: &str) -> Result<Value> {
        let mut parts = vec![self.account.as_bytes()];
        parts.extend(ids.iter().map(|id| id.as_bytes()));
        let aad = labelled(label, &parts);
        self.seeds
            .iter()
            .rev()
            .find_map(|seed| crypto::open_blob(&derive(seed, "self"), blob, &aad).ok())
            .and_then(|plain| serde_json::from_slice(&plain).ok())
            .ok_or(Refused)
    }
}

/// What a generation signs about the next one.
fn succession(next: &Bundle) -> Vec<u8> {
    labelled(
        "bundle",
        &[
            next.account.as_bytes(),
            next.generation.to_string().as_bytes(),
            next.encrypt.as_bytes(),
            next.sign.as_bytes(),
        ],
    )
}

/// The newest of `published` that follows from keys known to be a person's.
/// A server that swaps a key, or leaves one out, breaks the chain.
pub fn follow<'a>(known: &'a Bundle, published: &'a [Bundle]) -> Result<&'a Bundle> {
    let mut later: Vec<&Bundle> = published
        .iter()
        .filter(|bundle| bundle.generation > known.generation)
        .collect();
    later.sort_by_key(|bundle| bundle.generation);
    let mut current = known;
    for bundle in later {
        if bundle.account != known.account || bundle.generation != current.generation + 1 {
            return Err(Refused);
        }
        let signature = bundle.previous.as_deref().ok_or(Refused)?;
        crypto::verify(&current.sign, signature, &succession(bundle))?;
        current = bundle;
    }
    Ok(current)
}
