//! The primitives chats are built on: X25519, HKDF-SHA256, AES-256-GCM,
//! Ed25519 and HPKE (RFC 9180, base mode). The formats are version 1 of the
//! host contract; `vectors.json` pins them against the
//! independent implementations in the host's tests and its web app.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use hpke::{Deserializable, Kem, OpModeR, OpModeS, Serializable};
use sha2::{Digest, Sha256};

type Wrap = hpke::kem::X25519HkdfSha256;
type Schedule = hpke::kdf::HkdfSha256;
type Cipher = hpke::aead::AesGcm256;

const LABEL: &str = "neosian chat 1 ";
const NONCE: usize = 12;
const ENCAPPED: usize = 32;

/// Every failure is this one: a reader learns that something was refused,
/// never which check it got past.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused;

pub type Result<T> = std::result::Result<T, Refused>;
pub type Key = [u8; 32];

pub fn b64(data: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(data)
}

pub fn unb64(text: &str) -> Result<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(text).map_err(|_| Refused)
}

pub fn key(text: &str) -> Result<Key> {
    unb64(text)?.try_into().map_err(|_| Refused)
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the operating system provides random bytes");
    bytes
}

/// Each part after its length in four big-endian bytes, so no two lists of
/// parts give the same bytes.
pub fn joined(parts: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for part in parts {
        let length = u32::try_from(part.len()).expect("a part is far below 4 GiB");
        out.extend_from_slice(&length.to_be_bytes());
        out.extend_from_slice(part);
    }
    out
}

pub fn labelled(label: &str, parts: &[&[u8]]) -> Vec<u8> {
    let mut out = joined(&[format!("{LABEL}{label}").as_bytes()]);
    out.extend(joined(parts));
    out
}

pub fn sha256(data: &[u8]) -> Key {
    Sha256::digest(data).into()
}

pub fn derive(secret: &[u8], label: &str) -> Key {
    expand(secret, format!("{LABEL}{label}").as_bytes())
}

/// The same for more than a label.
pub fn expand(secret: &[u8], info: &[u8]) -> Key {
    let mut out = [0; 32];
    hkdf::Hkdf::<Sha256>::new(None, secret)
        .expand(info, &mut out)
        .expect("32 bytes is a valid length");
    out
}

pub fn public_half(private: &Key) -> String {
    let secret = x25519_dalek::StaticSecret::from(*private);
    b64(x25519_dalek::PublicKey::from(&secret).as_bytes())
}

pub fn encrypt(key: &Key, nonce: [u8; NONCE], aad: &[u8], plain: &[u8]) -> Vec<u8> {
    Aes256Gcm::new(key.into())
        .encrypt(&Nonce::from(nonce), Payload { msg: plain, aad })
        .expect("a message is far below the cipher's limit")
}

pub fn decrypt(key: &Key, nonce: &[u8], aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>> {
    let nonce: [u8; NONCE] = nonce.try_into().map_err(|_| Refused)?;
    Aes256Gcm::new(key.into())
        .decrypt(&Nonce::from(nonce), Payload { msg: sealed, aad })
        .map_err(|_| Refused)
}

/// A blob that starts with its random nonce.
pub fn open_blob(key: &Key, blob: &str, aad: &[u8]) -> Result<Vec<u8>> {
    let bytes = unb64(blob)?;
    let (nonce, sealed) = bytes.split_at_checked(NONCE).ok_or(Refused)?;
    decrypt(key, nonce, aad, sealed)
}

pub fn seal_blob(key: &Key, aad: &[u8], plain: &[u8]) -> String {
    let nonce: [u8; NONCE] = random();
    let mut out = nonce.to_vec();
    out.extend(encrypt(key, nonce, aad, plain));
    b64(&out)
}

/// The encapsulated key and the ciphertext in one, the additional data empty.
pub fn hpke_seal(public: &str, info: &[u8], plain: &[u8]) -> Result<String> {
    let to = <Wrap as Kem>::PublicKey::from_bytes(&key(public)?).map_err(|_| Refused)?;
    let (encapped, sealed) =
        hpke::single_shot_seal::<Cipher, Schedule, Wrap>(&OpModeS::Base, &to, info, plain, &[])
            .map_err(|_| Refused)?;
    let mut out = encapped.to_bytes().to_vec();
    out.extend(sealed);
    Ok(b64(&out))
}

pub fn hpke_open(private: &Key, info: &[u8], sealed: &str) -> Result<Vec<u8>> {
    let bytes = unb64(sealed)?;
    let (encapped, sealed) = bytes.split_at_checked(ENCAPPED).ok_or(Refused)?;
    let mine = <Wrap as Kem>::PrivateKey::from_bytes(private).map_err(|_| Refused)?;
    let encapped = <Wrap as Kem>::EncappedKey::from_bytes(encapped).map_err(|_| Refused)?;
    hpke::single_shot_open::<Cipher, Schedule, Wrap>(
        &OpModeR::Base,
        &mine,
        &encapped,
        info,
        sealed,
        &[],
    )
    .map_err(|_| Refused)
}

pub fn signing_half(seed: &Key) -> String {
    b64(SigningKey::from_bytes(seed).verifying_key().as_bytes())
}

pub fn sign(seed: &Key, data: &[u8]) -> String {
    b64(&SigningKey::from_bytes(seed).sign(data).to_bytes())
}

/// Strict verification: a signature has one valid form, and a key of small
/// order signs nothing.
pub fn verify(public: &str, signature: &str, data: &[u8]) -> Result<()> {
    let key = VerifyingKey::from_bytes(&key(public)?).map_err(|_| Refused)?;
    let signature = Signature::from_slice(&unb64(signature)?).map_err(|_| Refused)?;
    key.verify_strict(data, &signature).map_err(|_| Refused)
}
