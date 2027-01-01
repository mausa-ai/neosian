//! The pictures that the session's agent looked at, the newest of them and only in
//! memory. An event names them; a page asks for the one it shows. Only then is it
//! decoded and written anew, so of the file itself nothing goes out.

use std::collections::{BTreeMap, VecDeque};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::hex;
use crate::chat::crypto::{b64, random};
use crate::chat::picture::{FILE_BYTES, measured, within};

/// One day of one agent has twice as many; hardly any is looked at twice.
const MANY: usize = 80;
const BYTES: usize = 48 * 1024 * 1024;
/// Of one step, as many as its event can name.
const STEP: usize = 20;
/// The host passes on as much in one frame, and sixteen of them for a picture.
const PART: usize = 128 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Small,
    Large,
}

struct One {
    id: String,
    file: Vec<u8>,
}

#[derive(Default)]
pub struct Looked {
    all: VecDeque<One>,
    bytes: usize,
    /// What a step gave so far, by the step. Its last event names them.
    given: BTreeMap<String, Vec<Value>>,
    /// Remote control is off: nothing is kept for a page.
    pub off: bool,
}

impl Looked {
    /// A step gave the agent a picture. What is none is left out, and the step stands
    /// there without it.
    pub fn take(&mut self, event: &Map<String, Value>) {
        let word = |key: &str| event.get(key).and_then(Value::as_str);
        let (Some(step), Some(data)) = (word("of"), word("data")) else {
            return;
        };
        let longest = usize::try_from(FILE_BYTES).unwrap_or(usize::MAX) / 3 * 4;
        if self.off || data.len() > longest {
            return;
        }
        let Ok(file) = STANDARD.decode(data) else {
            return;
        };
        if self.given.get(step).is_some_and(|all| all.len() >= STEP) {
            return;
        }
        if let Some(picture) = self.keep(file) {
            self.given.entry(step.to_owned()).or_default().push(picture);
        }
    }

    /// Have it for a page, which is told this of it. None when it is no picture.
    pub fn keep(&mut self, file: Vec<u8>) -> Option<Value> {
        if self.off || file.len() as u64 > FILE_BYTES {
            return None;
        }
        let (width, height) = measured(&file)?;
        let id = hex(&random::<16>());
        let picture = json!({"id": id, "width": width, "height": height});
        self.bytes += file.len();
        self.all.push_back(One { id, file });
        while self.all.len() > MANY || self.bytes > BYTES {
            let Some(gone) = self.all.pop_front() else {
                break;
            };
            self.bytes -= gone.file.len();
        }
        Some(picture)
    }

    /// The pictures of a step that is over.
    pub fn of(&mut self, step: &str) -> Option<Value> {
        self.given.remove(step).map(Value::Array)
    }

    /// The turn is over. What a step gave that never ended is on no page.
    pub fn end(&mut self) {
        self.given.clear();
    }

    /// Nobody is to see any of it any more.
    pub fn forget(&mut self) {
        *self = Self {
            off: self.off,
            ..Self::default()
        };
    }

    /// A picture as text in parts, or none when it is gone or none.
    pub fn parts(&self, id: &str, size: Size) -> Vec<String> {
        let Some(one) = self.all.iter().find(|one| one.id == id) else {
            return vec![];
        };
        let (side, bytes) = match size {
            Size::Small => (480, 48 * 1024),
            Size::Large => (2048, 1536 * 1024),
        };
        let Ok(made) = within(&one.file, side, bytes) else {
            return vec![];
        };
        let text = b64(&made.data);
        let parts = text.as_bytes().chunks(PART);
        parts
            .map(|part| String::from_utf8_lossy(part).into_owned())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{BYTES, Looked, MANY, STEP, Size};
    use crate::chat::crypto::unb64;
    use crate::control::kept::Kept;
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use image::{ImageFormat, RgbImage};
    use serde_json::{Value, json};
    use std::io::Cursor;

    fn drawn(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let mut file = Cursor::new(vec![]);
        let picture = RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([(x * 7) as u8, (y * 5) as u8, (x ^ y) as u8])
        });
        picture.write_to(&mut file, format).unwrap();
        file.into_inner()
    }

    fn gave(kept: &mut Kept, step: &str, file: &[u8]) {
        let data = STANDARD.encode(file);
        kept.take(&json!({"kind": "picture", "of": step, "data": data}).to_string());
    }

    /// The step ends. Answers which pictures its event names.
    fn done(kept: &mut Kept, step: &str) -> Vec<Value> {
        let after = kept.nothing().after;
        let end = json!({"kind": "done", "id": step, "ok": true, "output": "", "pictures": ["x"]});
        kept.take(&end.to_string());
        let run = kept.run.clone();
        let given = kept.after(Some(&run), after).unwrap();
        let event: Value = serde_json::from_str(&given.events[0]).unwrap();
        event["pictures"].as_array().cloned().unwrap_or_default()
    }

    fn sent(looked: &Looked, id: &Value, size: Size) -> Vec<u8> {
        unb64(&looked.parts(id.as_str().unwrap(), size).concat()).unwrap()
    }

    #[test]
    fn a_step_names_its_pictures_and_a_page_gets_them_in_two_sizes() {
        let mut kept = Kept::new("shop");
        let file = drawn(1600, 900, ImageFormat::Png);
        gave(&mut kept, "one", &file);
        gave(&mut kept, "two", &drawn(300, 200, ImageFormat::Jpeg));
        // What the plugin itself says of names does not count.
        assert_eq!(done(&mut kept, "none").len(), 0);
        let named = done(&mut kept, "one");
        assert_eq!(named.len(), 1);
        assert_eq!(
            (&named[0]["width"], &named[0]["height"]),
            (&json!(1600), &json!(900))
        );
        assert_eq!(done(&mut kept, "two").len(), 1);
        assert_eq!(done(&mut kept, "one").len(), 0);

        let small = sent(&kept.looked, &named[0]["id"], Size::Small);
        let large = sent(&kept.looked, &named[0]["id"], Size::Large);
        let of = |data: &[u8]| {
            image::load_from_memory(data)
                .unwrap()
                .to_rgb8()
                .dimensions()
        };
        assert_eq!((of(&small), of(&large)), ((480, 270), (1600, 900)));
        assert!(small.len() <= 48 * 1024 && large.len() <= 1536 * 1024);
        assert_ne!(large, file, "it is written anew");
        assert!(kept.looked.parts("0", Size::Small).is_empty());
    }

    #[test]
    fn what_is_no_picture_leaves_the_step_as_it_is() {
        let mut kept = Kept::new("shop");
        let mut huge = drawn(4, 4, ImageFormat::Png);
        huge[16..24].copy_from_slice(&[0, 1, 0x86, 0xa0, 0, 1, 0x86, 0xa0]); // 100,000 wide and high
        for file in [&b"<svg onload='x'/>"[..], b"%PDF-1.7", b"", &huge] {
            gave(&mut kept, "one", file);
        }
        kept.take(r#"{"kind":"picture","of":"one","data":"no base64"}"#);
        kept.take(r#"{"kind":"picture","of":"one"}"#);
        assert_eq!(done(&mut kept, "one").len(), 0);

        // One that breaks off is named, since only its beginning was read, and is not given.
        let whole = drawn(400, 400, ImageFormat::Png);
        gave(&mut kept, "two", &whole[..whole.len() / 2]);
        let named = done(&mut kept, "two");
        let id = named[0]["id"].as_str().unwrap();
        assert!(kept.looked.parts(id, Size::Small).is_empty());
    }

    #[test]
    fn the_newest_stay_and_the_conversation_is_whole() {
        let mut kept = Kept::new("shop");
        let file = drawn(64, 64, ImageFormat::Png);
        let mut named = vec![];
        for n in 0..200 {
            kept.take(&json!({"kind": "text", "step": n.to_string(), "add": "a"}).to_string());
            gave(&mut kept, "one", &file);
            named.extend(done(&mut kept, "one"));
        }
        assert_eq!((named.len(), kept.looked.all.len()), (200, MANY));
        let there = |one: &Value| {
            !kept
                .looked
                .parts(one["id"].as_str().unwrap(), Size::Small)
                .is_empty()
        };
        assert!(!there(&named[0]) && there(&named[199]) && there(&named[200 - MANY]));
        let all = kept.after(None, 0).unwrap();
        assert_eq!((all.first, all.events.len()), (1, 400));

        // Large ones go by their size.
        let mut looked = Looked::default();
        let mut large = drawn(8, 8, ImageFormat::Png);
        large.resize(BYTES / 4, 0);
        let data = STANDARD.encode(&large);
        for _ in 0..9 {
            let event = json!({"of": "one", "data": data});
            looked.take(event.as_object().unwrap());
            assert!(looked.bytes <= BYTES);
        }
        assert_eq!(looked.all.len(), 4);
    }

    #[test]
    fn one_step_names_only_so_many_and_none_while_it_is_off() {
        let mut kept = Kept::new("shop");
        let file = drawn(8, 8, ImageFormat::Png);
        for _ in 0..STEP + 5 {
            gave(&mut kept, "one", &file);
        }
        assert_eq!(done(&mut kept, "one").len(), STEP);
        kept.looked.off = true;
        kept.looked.forget();
        gave(&mut kept, "two", &file);
        assert_eq!(done(&mut kept, "two").len(), 0);
        assert!(kept.looked.all.is_empty() && kept.looked.off);
    }
}
