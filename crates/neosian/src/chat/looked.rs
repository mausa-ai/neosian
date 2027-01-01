//! What the agent looked at, kept with its conversation. A hook puts each picture aside
//! (`record/looked.rs`), and the process that sends the turns sends them after those: to the
//! page of the session where `show` puts what the agent shows, encrypted as that is. The
//! message says when it was looked at, in which turn and by which step, so that it stands
//! there. Only the pictures of a turn that the store has go (`record/looked/turn.rs`).
//! What cannot be sent now waits; a sign-out and a pause remove it.

use std::fs;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::act_pictures::SECONDS;
use super::crypto::sha256;
use super::host::Fail;
use super::people::one_line;
use super::picture::{FILE_BYTES, make};
use super::pictures::{MOST, Ready};
use super::service::within;
use super::session::{Me, is_name};
use crate::login::local;
use crate::store::fileio::{remove_file, remove_tree};

const FOLDER: &str = "looked";
/// Beside the folder: that one has to go while a sender has this open.
const LOCK: &str = "looked.lock";
/// The folder of a stored turn: this and its number.
const TURN: &str = "turn-";
const TITLE_CHARS: usize = 300;
const HEAD: u64 = 64 * 1024;
/// How long the host is given when it says that this was too much at once.
const BREATH: Duration = Duration::from_secs(10);

/// What is known of a picture beside its file, in the line before it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub struct About {
    pub at: String,
    /// The step that gave it, by its client's ID.
    pub call: Option<String>,
    pub title: String,
    pub agent: String,
    pub project: Option<String>,
    /// The person gave it with the prompt: no step has it.
    #[serde(default)]
    pub given: bool,
}

/// What a message says of the pictures in it, when nobody chose them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Looked {
    pub at: String,
    /// The turn it belongs to, as the store counts them.
    pub turn: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub given: bool,
}

impl Looked {
    pub fn read(value: &Value) -> Option<Self> {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        Some(Self {
            at: text("at")?,
            turn: value.get("turn").and_then(Value::as_u64)?,
            call: text("call"),
            given: value.get("given") == Some(&Value::Bool(true)),
        })
    }
}

/// What a picture can be called.
pub fn named(title: &str) -> String {
    one_line(title, TITLE_CHARS)
}

/// Where the pictures of a conversation wait.
pub fn folder(home: &Path, id: &str) -> PathBuf {
    home.join(FOLDER).join(id)
}

/// In that folder, where those of stored turn `turn` wait.
pub fn numbered(turn: u64) -> String {
    format!("{TURN}{turn}")
}

/// The turn whose folder this is, once it is stored.
pub fn number(name: &str) -> Option<u64> {
    name.strip_prefix(TURN)?.parse().ok()
}

/// The conversation is not kept any more.
pub fn drop_waiting(home: &Path, id: &str) -> io::Result<()> {
    remove_all(&folder(home, id))
}

/// Whoever signs in next must not get them.
pub fn forget(home: &Path) -> io::Result<()> {
    remove_all(&home.join(FOLDER))
}

/// A hook can put one more there at this moment.
fn remove_all(folder: &Path) -> io::Result<()> {
    for _ in 0..5 {
        if remove_tree(folder).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    remove_tree(folder)
}

/// One look at a folder that may be gone: its folders, or its files.
pub fn listed(folder: &Path, folders: bool) -> Vec<String> {
    let all = fs::read_dir(folder).into_iter().flatten().flatten();
    let all = all.filter(|one| one.file_type().is_ok_and(|of| of.is_dir() == folders));
    let all = all.map(|one| one.file_name().to_string_lossy().into_owned());
    let mut all: Vec<String> = all.filter(|name| !name.starts_with('.')).collect();
    all.sort();
    all
}

/// Nothing when it is not what a hook writes.
fn read(file: &Path) -> io::Result<Option<(About, Vec<u8>)>> {
    let mut from = BufReader::new(fs::File::open(file)?);
    let (mut head, mut data) = (Vec::new(), Vec::new());
    from.by_ref().take(HEAD).read_until(b'\n', &mut head)?;
    from.take(FILE_BYTES + 1).read_to_end(&mut data)?;
    Ok(serde_json::from_slice(&head)
        .ok()
        .map(|about| (about, data)))
}

/// Send what waits, the oldest first, until `over`. Answers how many pictures went.
pub fn send(home: &Path, over: &dyn Fn() -> bool) -> usize {
    let off = || local::capture_off(home).unwrap_or(true);
    let root = home.join(FOLDER);
    if !root.exists() || off() || !super::machine::opened(home) {
        return 0;
    }
    // Only one process sends, or a picture would go twice.
    let Some(_alone) = alone(home) else {
        return 0;
    };
    let mut sent = 0;
    for id in listed(&root, true).iter().filter(|id| is_name(id)) {
        let folder = folder(home, id);
        let turns = listed(&folder, true);
        let mut turns: Vec<u64> = turns.iter().filter_map(|name| number(name)).collect();
        turns.sort_unstable();
        for turn in turns {
            let of = folder.join(numbered(turn));
            loop {
                if over() || off() {
                    return sent;
                }
                let Some(next) = Next::of(&of) else {
                    break;
                };
                match next.send(home, id, turn) {
                    Ok(()) => sent += next.files.len(),
                    Err(Fail::Refused { status: 429, .. }) if !over() => {
                        std::thread::sleep(BREATH);
                        continue;
                    }
                    // Only this message is refused: the others go, and the next run asks
                    // for it again.
                    Err(Fail::Refused { status, .. })
                        if (400..500).contains(&status) && ![401, 403, 429].contains(&status) =>
                    {
                        break;
                    }
                    Err(_) => return sent,
                }
                for file in &next.files {
                    let _ = remove_file(&of.join(file));
                }
            }
            let _ = fs::remove_dir(&of); // Only when it is empty.
        }
        let _ = fs::remove_dir(&folder);
    }
    sent
}

fn alone(home: &Path) -> Option<fs::File> {
    let mut options = crate::store::fileio::private();
    let file = options.create(true).truncate(false).write(true);
    let file = file.open(home.join(LOCK)).ok()?;
    file.try_lock().ok().map(|()| file)
}

/// What goes in one message: pictures of one step.
struct Next {
    files: Vec<String>,
    about: About,
    ready: Vec<Ready>,
}

impl Next {
    fn of(folder: &Path) -> Option<Self> {
        let mut next: Option<Self> = None;
        for name in listed(folder, false) {
            let file = folder.join(&name);
            let (about, data) = match read(&file) {
                Ok(Some(found)) => found,
                Ok(None) => {
                    let _ = remove_file(&file); // Nothing can be made of it.
                    continue;
                }
                Err(_) => break, // It stays for the next run.
            };
            let next = next.get_or_insert_with(|| Self {
                files: vec![],
                about: about.clone(),
                ready: vec![],
            });
            let same = next.about == about && next.files.len() < MOST;
            if !same {
                break;
            }
            next.files.push(name);
            if let Ok(made) = make(&data) {
                next.ready.push(Ready::of(made, named(&about.title)));
            }
        }
        next
    }

    fn send(&self, home: &Path, id: &str, turn: u64) -> super::host::Result<()> {
        if self.ready.is_empty() {
            return Ok(()); // It looked like a picture and is none.
        }
        let me = Me {
            agent: Some(self.about.agent.clone()),
            project: self.about.project.clone(),
            session: Some(id.to_owned()),
            ..Me::default()
        };
        let looked = Looked {
            at: self.about.at.clone(),
            turn,
            call: self.about.call.clone(),
            given: self.about.given,
        };
        // The same message under the same ID: when the answer to an earlier try was lost,
        // the host says that it has it.
        let name = sha256(format!("looked\0{id}\0{}", self.files.join("\0")).as_bytes());
        let name = uuid::Builder::from_custom_bytes(name[..16].try_into().expect("16 bytes"));
        let name = name.into_uuid().to_string();
        match within(home, &me.noted(home), SECONDS, |chats| {
            let page = chats.page_of(id)?;
            let sent = chats.upload(&page.id, &self.ready)?;
            chats.shows(&page, "", &sent, None, Some((name.clone(), looked.clone())))
        }) {
            // It has a message of this ID.
            Err(fail) if fail.code() == "conflict" => Ok(()),
            done => done.map(|_| ()),
        }
    }
}
