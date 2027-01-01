//! The pictures of a message. The message describes each and holds its key;
//! the picture lies beside it at the host, encrypted.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Value, json};

use super::crypto::{self, Refused, b64, decrypt, encrypt, labelled};
use super::envelope::whole;
use super::host::{Fail, Result};
use super::people::one_line;
use super::picture::{self, BYTES, FILE_BYTES, Made, SIDE, Why};
use super::videos;
use super::words::{fill, say};
use super::{film, videos::Ready as Video};
use crate::clients::context::shell_join;

/// The most pictures one message has.
pub const MOST: usize = 4;
const ABOUT_CHARS: usize = 500;
/// A key encrypts one picture, so its nonce never repeats.
const ZERO: [u8; 12] = [0; 12];
/// A file says at its beginning what it is.
const HEAD: u64 = 16;
/// What the encryption adds to a picture.
const TAG: usize = 16;

/// What a message says of one of its pictures. The key goes nowhere else.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Picture {
    #[serde(skip)]
    pub id: String,
    #[serde(skip)]
    key: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub bytes: u64,
    pub width: u64,
    pub height: u64,
    /// What its sender says is on it.
    pub about: String,
}

fn place(chat: &str, id: &str) -> Vec<u8> {
    labelled("picture", &[chat.as_bytes(), id.as_bytes()])
}

impl Picture {
    /// The pictures of a message, without what no neosian writes.
    pub fn list(value: &Value) -> Vec<Self> {
        let given = value.as_array().into_iter().flatten().take(MOST);
        given.filter_map(Self::read).collect()
    }

    fn read(value: &Value) -> Option<Self> {
        let text = |key: &str| value.get(key).and_then(Value::as_str);
        let number = |key: &str, most: usize| {
            let found = value.get(key).map(whole)?;
            (1..=most as u64).contains(&found).then_some(found)
        };
        let id = text("id").filter(|id| {
            uuid::Uuid::try_parse(id).is_ok_and(|parsed| parsed.to_string() == **id)
        })?;
        let kind = text("type").filter(|kind| ["image/png", "image/jpeg"].contains(kind))?;
        let about = one_line(text("about")?, ABOUT_CHARS);
        Some(Self {
            id: id.into(),
            key: text("key")?.into(),
            kind: kind.into(),
            bytes: number("bytes", BYTES)?,
            width: number("width", SIDE as usize)?,
            height: number("height", SIDE as usize)?,
            about: Some(about).filter(|about| !about.is_empty())?,
        })
    }

    /// As the encrypted message holds it.
    pub fn written(&self) -> Value {
        json!({"id": self.id, "key": self.key, "type": self.kind, "bytes": self.bytes,
            "width": self.width, "height": self.height, "about": self.about})
    }

    /// Encrypt a picture for the messages of `chat`.
    pub fn seal(chat: &str, ready: &Ready) -> (Self, Vec<u8>) {
        let (id, key) = (uuid::Uuid::new_v4().to_string(), crypto::random());
        let made = &ready.made;
        let sealed = encrypt(&key, ZERO, &place(chat, &id), &made.data);
        let one = Self {
            id,
            key: b64(&key),
            kind: made.kind.into(),
            bytes: made.data.len() as u64,
            width: made.width.into(),
            height: made.height.into(),
            about: ready.about.clone(),
        };
        (one, sealed)
    }

    /// Open what the host has under its ID: this picture, of this chat, as its
    /// message describes it, or nothing.
    pub fn open(&self, chat: &str, sealed: &[u8]) -> crypto::Result<Vec<u8>> {
        if sealed.len() as u64 != self.bytes + TAG as u64 {
            return Err(Refused);
        }
        let key = crypto::key(&self.key)?;
        let data = decrypt(&key, &ZERO, &place(chat, &self.id), sealed)?;
        let as_said = picture::is(&data, &self.kind, self.width as u32, self.height as u32);
        as_said.then_some(data).ok_or(Refused)
    }
}

/// The most the host answers for one.
pub const SEALED_BYTES: u64 = (BYTES + TAG) as u64;

/// A picture that can be sent.
#[derive(Debug)]
pub struct Ready {
    made: Made,
    about: String,
}

impl Ready {
    /// One that neosian took itself, with what it is called.
    pub fn of(made: Made, about: String) -> Self {
        Self { made, about }
    }
}

/// The directory a session works in and those for temporary files. An agent
/// that was talked into it must not send a picture from anywhere else.
fn places() -> Vec<PathBuf> {
    let temporary = [
        Some(std::env::temp_dir()),
        cfg!(unix).then(|| "/tmp".into()),
    ];
    let real = |at: PathBuf| at.canonicalize().ok().filter(|at| at.parent().is_some());
    let mut places: Vec<PathBuf> = temporary.into_iter().flatten().filter_map(real).collect();
    let home = std::env::home_dir().and_then(|home| home.canonicalize().ok());
    let here = std::env::current_dir().ok().and_then(real);
    places.extend(here.filter(|here| is_work(here, home.as_deref())));
    places
}

/// Whether a session in `here` works on something of its own. In the person's
/// home directory, or above it, everything they have is below.
fn is_work(here: &Path, home: Option<&Path>) -> bool {
    home.is_none_or(|home| !home.starts_with(here))
}

/// `path | what is on it`, for each one that an agent gave: pictures, or one video.
pub fn ready(given: &[String]) -> Result<(Vec<Ready>, Option<Video>)> {
    if given.len() > MOST {
        return Err(Fail::said("many_pictures"));
    }
    let places = places();
    let mut pictures = Vec::new();
    for one in given {
        match from(one, &places)? {
            Given::Picture(one) => pictures.push(one),
            Given::Video(one) if given.len() == 1 => return Ok((vec![], Some(one))),
            Given::Video(_) => return Err(Fail::said("video_alone")),
        }
    }
    Ok((pictures, None))
}

#[derive(Debug)]
enum Given {
    Picture(Ready),
    Video(Video),
}

fn from(given: &str, places: &[PathBuf]) -> Result<Given> {
    let (path, about) = given.split_once('|').unwrap_or((given, ""));
    let (path, about) = (path.trim(), one_line(about, ABOUT_CHARS));
    let shown = one_line(path, 300);
    // A Mac names its recordings with spaces, and one answer is a command to run.
    let word = shell_join(std::slice::from_ref(&shown));
    let fail = |key: &str| Fail::Said(fill(key, &[("path", &shown), ("word", &word)]));
    if about.is_empty() || path.is_empty() {
        return Err(Fail::said("picture_about"));
    }
    // Links are followed first: where it really is decides.
    let real = Path::new(path)
        .canonicalize()
        .map_err(|_| fail("picture_missing"))?;
    if !places.iter().any(|place| real.starts_with(place)) {
        return Err(fail("picture_elsewhere"));
    }
    let mut file = std::fs::File::open(&real).map_err(|_| fail("picture_missing"))?;
    if !file.metadata().is_ok_and(|found| found.is_file()) {
        return Err(fail("picture_missing"));
    }
    let data = contents(&mut file).map_err(|_| fail("picture_missing"))?;
    let size = data.len() as u64;
    if film::is(&data) {
        let film = match film::read(&data) {
            _ if size > videos::BYTES => Err(fail("video_large")),
            Err(film::Why::Kind) => Err(fail("video_kind")),
            Err(film::Why::Broken) => Err(fail("video_broken")),
            Ok(film) => Ok(film),
        }?;
        return Ok(Given::Video(Video { film, data, about }));
    }
    if size > FILE_BYTES {
        return Err(fail("picture_large"));
    }
    let made = picture::make(&data).map_err(|why| {
        fail(match why {
            Why::Kind => "picture_kind",
            Why::Broken => "picture_broken",
            Why::Large => "picture_large",
        })
    })?;
    Ok(Given::Picture(Ready { made, about }))
}

/// The file, and no more of it than shows that it is too large for what it is.
fn contents(file: &mut std::fs::File) -> std::io::Result<Vec<u8>> {
    let mut data = Vec::new();
    file.by_ref().take(HEAD).read_to_end(&mut data)?;
    let most = match film::is(&data) {
        true => videos::BYTES,
        false => FILE_BYTES,
    };
    file.take(most + 1 - HEAD).read_to_end(&mut data)?;
    Ok(data)
}

fn sizes(one: &Picture) -> [(&'static str, String); 3] {
    [
        ("width", one.width.to_string()),
        ("height", one.height.to_string()),
        ("size", one.bytes.div_ceil(1024).to_string()),
    ]
}

/// What went out, so that an agent sees what became of a large one.
pub fn sent(pictures: &[Picture]) -> String {
    let lines = pictures.iter().map(|one| {
        let sizes = sizes(one);
        fill(
            "picture_sent",
            &sizes.each_ref().map(|(key, value)| (*key, &**value)),
        )
    });
    lines.collect::<Vec<_>>().join(", ")
}

/// Below a message: what its sender says of each picture, and how to see one.
/// They are told and not given: a picture costs its reader a lot.
pub fn told(pictures: &[Picture], chat: &str, seq: u64) -> Vec<String> {
    let mut lines = Vec::new();
    for (at, one) in pictures.iter().enumerate() {
        let (number, sizes) = ((at + 1).to_string(), sizes(one));
        let mut words = vec![("number", &*number)];
        words.extend(sizes.iter().map(|(key, value)| (*key, &**value)));
        lines.push(fill("picture_line", &words));
        lines.push(super::show::quoted(&one.about));
    }
    if !lines.is_empty() {
        let words = [("chat", chat), ("seq", &*seq.to_string())];
        lines.push(fill("picture_look", &words));
        if pictures.len() > 1 {
            lines.push(say("picture_which"));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageFormat, RgbImage};

    const CHAT: &str = "018f0000-0000-7000-8000-0000000000c1";

    fn png(at: &Path) {
        let picture = DynamicImage::from(RgbImage::new(40, 30));
        picture.save_with_format(at, ImageFormat::Png).unwrap();
    }

    fn home(name: &str) -> PathBuf {
        let name = format!("neosian-pictures-{name}-{}", std::process::id());
        let home = std::env::temp_dir().join(name);
        std::fs::create_dir_all(home.join("work")).unwrap();
        home.canonicalize().unwrap()
    }

    fn why(given: &str, places: &[PathBuf]) -> String {
        super::from(given, places).unwrap_err().text()
    }

    fn from(given: &str, places: &[PathBuf]) -> Result<Ready> {
        match super::from(given, places)? {
            Given::Picture(one) => Ok(one),
            Given::Video(_) => panic!("a video"),
        }
    }

    #[test]
    fn only_a_picture_of_the_work_or_a_temporary_one_is_taken() {
        let home = home("places");
        let (work, other) = (home.join("work"), home.join("private.png"));
        let places = [work.clone()];
        for at in [&work.join("shot.png"), &other] {
            png(at);
        }
        let of = |at: &Path| format!("{} | The page", at.display());
        let taken = from(&of(&work.join("shot.png")), &places).unwrap();
        assert_eq!((taken.made.width, taken.about.as_str()), (40, "The page"));
        // Not from beside it, however it is written.
        for at in [&other, &work.join("../private.png")] {
            let path = one_line(&at.display().to_string(), 300);
            let refused = fill("picture_elsewhere", &[("path", &path)]);
            assert_eq!(why(&of(at), &places), refused);
        }
        #[cfg(unix)]
        {
            let link = work.join("link.png");
            std::os::unix::fs::symlink(&other, &link).unwrap();
            assert!(why(&of(&link), &places).contains("link.png"));
            // A directory whose name only begins the same is another one.
            let beside = home.join("work-2");
            std::fs::create_dir_all(&beside).unwrap();
            png(&beside.join("shot.png"));
            assert!(from(&of(&beside.join("shot.png")), &places).is_err());
        }
        std::fs::write(work.join("notes.png"), "words").unwrap();
        for bad in ["notes.png", "none.png", "."] {
            assert!(from(&of(&work.join(bad)), &places).is_err(), "{bad}");
        }
        for unsaid in [
            work.join("shot.png").display().to_string(),
            " | What".into(),
        ] {
            assert_eq!(why(&unsaid, &places), say("picture_about"));
        }
        assert!(ready(&vec![String::new(); 5]).is_err());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_home_directory_is_no_place_of_work_and_what_is_in_it_is() {
        let home = home("is-work");
        let is_work = |here: &Path| super::is_work(here, Some(&home));
        assert!(!is_work(&home));
        for above in home.ancestors() {
            assert!(!is_work(above), "{}", above.display());
        }
        assert!(is_work(&home.join("work")));
        // One beside it, also with a name that only begins the same.
        for name in ["other", &format!("{}-2", home.display())] {
            assert!(is_work(&home.with_file_name(name)), "{name}");
        }
        assert!(super::is_work(&home, None));
        // Those for temporary files stay, wherever the session runs.
        let temporary = std::env::temp_dir().canonicalize().unwrap();
        assert!(places().contains(&temporary));
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_picture_opens_only_as_the_one_its_message_describes() {
        let home = home("open");
        png(&home.join("work/shot.png"));
        let given = format!("{} |  A\npage ", home.join("work/shot.png").display());
        let ready = from(&given, std::slice::from_ref(&home)).unwrap();
        let (one, sealed) = Picture::seal(CHAT, &ready);
        assert_eq!(one.about, "A page");
        assert_eq!(one.open(CHAT, &sealed).unwrap(), ready.made.data);
        let mut changed = sealed.clone();
        changed[20] ^= 1;
        assert!(one.open(CHAT, &changed).is_err());
        assert!(one.open(CHAT, &sealed[..sealed.len() - 1]).is_err());
        assert!(one.open(&one.id, &sealed).is_err());
        let (other, _) = Picture::seal(CHAT, &ready);
        for (id, width) in [(&other.id, 40), (&one.id, 41)] {
            let as_other = Picture {
                id: id.clone(),
                width,
                ..one.clone()
            };
            assert!(as_other.open(CHAT, &sealed).is_err());
        }
        // The message carries it whole, and whoever prints it does not.
        assert_eq!(
            Picture::list(&json!([one.written()])),
            std::slice::from_ref(&one)
        );
        assert!(!json!(one).to_string().contains(&one.key));
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_description_that_no_neosian_writes_is_left_out() {
        let good = json!({"id": CHAT, "key": "k", "type": "image/png", "bytes": 1,
            "width": 2048, "height": 1.0, "about": "x"});
        assert_eq!(Picture::list(&json!(vec![good.clone(); 9])).len(), MOST);
        for (key, value) in [
            ("id", json!("../keys")),
            ("id", json!(CHAT.to_uppercase())),
            ("type", json!("image/svg+xml")),
            ("bytes", json!(BYTES + 1)),
            ("width", json!(2049)),
            ("height", json!(0)),
            ("height", json!(1.5)),
            ("about", json!(" ")),
            ("key", json!(null)),
        ] {
            let mut bad = good.clone();
            bad[key] = value;
            assert!(Picture::list(&json!([bad])).is_empty(), "{key}");
        }
        for none in [json!(null), json!({}), json!([null, 1])] {
            assert!(Picture::list(&none).is_empty());
        }
    }
}
