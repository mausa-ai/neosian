//! The video of a message on a session's page (the web app plays it, and nobody else
//! reads it). It goes as its file is, cut into pieces that the host keeps as it keeps
//! pictures, each encrypted; the message describes it and holds its key.

use serde::Serialize;
use serde_json::{Value, json};

use super::act_pictures::offered;
use super::crypto::{self, Key, b64, encrypt, labelled};
use super::film::Film;
use super::host::{Fail, Result};
use super::service::Chats;
use super::words::fill;

pub const PIECE: usize = 1024 * 1024;
/// As many pieces as the host takes with one message.
pub const MOST: usize = 32;
pub const BYTES: u64 = (PIECE * MOST) as u64;

/// A video that can be shown.
#[derive(Debug)]
pub struct Ready {
    pub film: Film,
    pub data: Vec<u8>,
    pub about: String,
}

/// What a message says of its video. The key goes nowhere else.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Video {
    #[serde(skip)]
    key: String,
    #[serde(rename = "type")]
    kind: &'static str,
    bytes: u64,
    width: u32,
    height: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    seconds: Option<u64>,
    /// The pieces that its first frame needs.
    #[serde(skip)]
    first: Vec<usize>,
    #[serde(skip)]
    pub pieces: Vec<String>,
    /// What the agent says happens in it.
    pub about: String,
}

/// The pieces before this one under the same key had other numbers, so no nonce repeats.
pub fn seal(key: &Key, chat: &str, id: &str, number: usize, data: &[u8]) -> Vec<u8> {
    let mut nonce = [0; 12];
    nonce[4..].copy_from_slice(&(number as u64).to_be_bytes());
    let place = labelled("video", &[chat.as_bytes(), id.as_bytes()]);
    encrypt(key, nonce, &place, data)
}

impl Video {
    /// What the message says, and the key to encrypt the pieces with.
    fn new(ready: &Ready) -> (Self, Key) {
        let (film, key) = (&ready.film, crypto::random());
        // With the up to 16 bytes that say what it is.
        let index = film.index.start.saturating_sub(16) / PIECE..=(film.index.end - 1) / PIECE;
        let mut first: Vec<usize> = std::iter::once(0).chain(index).collect();
        first.dedup();
        let pieces = ready.data.chunks(PIECE);
        let one = Self {
            key: b64(&key),
            kind: film.kind,
            bytes: ready.data.len() as u64,
            width: film.width,
            height: film.height,
            seconds: film.seconds,
            first,
            pieces: pieces.map(|_| uuid::Uuid::new_v4().to_string()).collect(),
            about: ready.about.clone(),
        };
        (one, key)
    }

    /// As the encrypted message holds it.
    pub fn written(&self) -> Value {
        json!({"key": self.key, "type": self.kind, "bytes": self.bytes,
            "width": self.width, "height": self.height, "seconds": self.seconds,
            "first": self.first, "pieces": self.pieces, "about": self.about})
    }

    pub fn sent(&self) -> String {
        let sizes = [
            self.width.into(),
            self.height.into(),
            self.bytes.div_ceil(1024),
        ];
        let [width, height, size] = sizes.map(|size| size.to_string());
        let words = [("width", &*width), ("height", &height), ("size", &size)];
        fill("video_sent", &words)
    }
}

impl Chats {
    /// Store the video of a message that is sent next.
    pub(super) fn upload_video(&self, chat: &str, ready: &Ready) -> Result<Video> {
        let (one, key) = Video::new(ready);
        for (number, (id, data)) in one.pieces.iter().zip(ready.data.chunks(PIECE)).enumerate() {
            let path = format!("chats/{chat}/pictures/{id}");
            let sealed = seal(&key, chat, id, number, data);
            // The same piece under the same ID is stored once.
            let done = match self.host.put_bytes(&path, &sealed) {
                Err(Fail::Unreachable) => self.host.put_bytes(&path, &sealed),
                done => done,
            };
            done.map_err(offered)?;
        }
        Ok(one)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::film::{self, tests::mp4_with};

    #[test]
    fn a_video_names_every_piece_and_those_of_its_first_frame() {
        for (filling, first, pieces) in [(10, vec![0], 1), (2 * PIECE, vec![0, 2], 3)] {
            let data = mp4_with(filling);
            let film = film::read(&data).unwrap();
            let about = "The start".to_owned();
            let (one, _) = Video::new(&Ready { film, data, about });
            assert_eq!((&one.first, one.pieces.len()), (&first, pieces));
            assert_eq!(one.written()["first"], json!(first));
            // The message carries it whole, and whoever prints it does not.
            assert!(!json!(one).to_string().contains(&one.key));
        }
        // The index of a large one can itself lie across two, or only its name before the second.
        for from in [PIECE - 160, PIECE] {
            let mut data = mp4_with(PIECE - 200);
            data.truncate(PIECE + 300);
            let film = Film {
                index: from..data.len(),
                ..film::read(&mp4_with(0)).unwrap()
            };
            let about = String::new();
            let (one, _) = Video::new(&Ready { film, data, about });
            assert_eq!(one.first, [0, 1]);
        }
    }
}
