//! One entry of a log as the host keeps it: compressed, filled up so that its length says
//! little, and sealed for the one place where it stands (DESIGN §40.60). The host never
//! has a key.

use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use hkdf::Hkdf;
use sha2::Sha256;

use crate::chat::crypto::{Key, Refused, Result, decrypt, encrypt, joined, random};

const LABEL: &str = "neosian log 1 ";
const NUMBER: usize = 4;
const NONCE: usize = 12;
/// No entry looks shorter than this.
const LEAST: usize = 256;
/// What an entry may hold once it is open. What the host takes sealed is far less.
const MOST: u64 = 64 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The projects of a person, their logs and the keys to them.
    Index,
    /// The changes to the documents of one project.
    Memory,
    /// The turns of one project.
    History,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Index => "index",
            Self::Memory => "memory",
            Self::History => "history",
        }
    }
}

/// Where an entry stands. Sealed for one place, it opens in no other.
#[derive(Clone, Copy, Debug)]
pub struct Place<'a> {
    pub kind: Kind,
    pub account: &'a str,
    pub log: &'a str,
    pub id: &'a str,
    /// Its number in the log. In a history nobody knows it before the host gives it.
    pub number: Option<u64>,
}

impl Place<'_> {
    fn bytes(&self, key: u32) -> Vec<u8> {
        let label = format!("{LABEL}{}", self.kind.as_str());
        let (key, number) = (key.to_string(), self.number.map(|one| one.to_string()));
        let mut parts = vec![&label, self.account, self.log, &key, self.id];
        parts.extend(number.as_deref());
        joined(&parts.iter().map(|part| part.as_bytes()).collect::<Vec<_>>())
    }
}

/// The key of the index for one generation of the person's keys.
pub fn index_key(seed: &Key) -> Key {
    let mut out = [0; 32];
    Hkdf::<Sha256>::new(None, seed)
        .expand(format!("{LABEL}index").as_bytes(), &mut out)
        .expect("32 bytes is a valid length");
    out
}

/// The next length that is used (Padmé): at most 12 percent more, and so few of them
/// that one says little about the text.
fn filled(length: usize) -> usize {
    let length = length.max(LEAST);
    let magnitude = length.ilog2();
    let free = magnitude - (magnitude.ilog2() + 1);
    length.next_multiple_of(1 << free)
}

fn packed(text: &str) -> Vec<u8> {
    let mut out = DeflateEncoder::new(vec![0; NUMBER], Compression::default());
    out.write_all(text.as_bytes())
        .expect("memory takes what it is given");
    let mut out = out.finish().expect("memory takes what it is given");
    let length = u32::try_from(out.len() - NUMBER).expect("an entry is far below 4 GiB");
    out[..NUMBER].copy_from_slice(&length.to_be_bytes());
    out.resize(filled(out.len()), 0);
    out
}

fn unpacked(plain: &[u8]) -> Result<String> {
    let (length, rest) = plain.split_first_chunk::<NUMBER>().ok_or(Refused)?;
    let (data, rest) = rest
        .split_at_checked(u32::from_be_bytes(*length) as usize)
        .ok_or(Refused)?;
    let mut text = String::new();
    let read = DeflateDecoder::new(data)
        .take(MOST + 1)
        .read_to_string(&mut text)
        .map_err(|_| Refused)?;
    let fits = read as u64 <= MOST && rest.iter().all(|byte| *byte == 0);
    fits.then_some(text).ok_or(Refused)
}

/// `number` says which key of the log this is, so that a reader finds it.
pub fn close(key: &Key, number: u32, place: &Place<'_>, text: &str) -> Vec<u8> {
    let nonce: [u8; NONCE] = random();
    let mut out = number.to_be_bytes().to_vec();
    out.extend(nonce);
    out.extend(encrypt(key, nonce, &place.bytes(number), &packed(text)));
    out
}

/// The number of the key that opens a body.
pub fn key_number(body: &[u8]) -> Result<u32> {
    let (number, _) = body.split_first_chunk::<NUMBER>().ok_or(Refused)?;
    Ok(u32::from_be_bytes(*number))
}

pub fn open(key: &Key, place: &Place<'_>, body: &[u8]) -> Result<String> {
    let number = key_number(body)?;
    let (nonce, sealed) = body[NUMBER..].split_at_checked(NONCE).ok_or(Refused)?;
    unpacked(&decrypt(key, nonce, &place.bytes(number), sealed)?)
}
