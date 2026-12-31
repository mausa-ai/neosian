//! What the agent looked at, kept with its conversation. A hook puts each picture aside
//! (`record/looked.rs`), and the process that sends the turns sends them after those: to the
//! page of the session where `show` puts what the agent shows, encrypted as that is. The
//! message says when it was looked at and by which step, so that it stands there.
//! What cannot be sent now waits; a sign-out and a pause remove it.

use std::fs;
use std::io::{BufRead, BufReader, Read};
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
const TITLE_CHARS: usize = 300;
const HEAD: u64 = 64 * 1024;
/// How long the host is given when it says that this was too much at once.
const BREATH: Duration = Duration::from_secs(10);

/// What is known of a picture beside its file, in the line before it.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct About {
    pub at: String,
    /// The step that gave it, by its client's ID.
    pub call: Option<String>,
    pub title: String,
    pub agent: String,
    pub project: Option<String>,
}

/// What a message says of the pictures in it, when nobody chose them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Looked {
    pub at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call: Option<String>,
}

impl Looked {
    pub fn read(value: &Value) -> Option<Self> {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        Some(Self {
            at: text("at")?,
            call: text("call"),
        })
    }
}

/// Where the pictures of a conversation wait.
pub fn folder(home: &Path, id: &str) -> PathBuf {
    home.join(FOLDER).join(id)
}

/// The conversation is not kept any more.
pub fn drop_waiting(home: &Path, id: &str) -> std::io::Result<()> {
    remove_tree(&folder(home, id))
}

/// Whoever signs in next must not get them.
pub fn forget(home: &Path) -> std::io::Result<()> {
    remove_tree(&home.join(FOLDER))
}

/// One look at a folder that may be gone.
fn listed(folder: &Path) -> Vec<String> {
    let all = fs::read_dir(folder).into_iter().flatten().flatten();
    let all = all.map(|one| one.file_name().to_string_lossy().into_owned());
    let mut all: Vec<String> = all.filter(|name| !name.starts_with('.')).collect();
    all.sort();
    all
}

fn read(file: &Path) -> Option<(About, Vec<u8>)> {
    let mut from = BufReader::new(fs::File::open(file).ok()?);
    let mut head = String::new();
    from.by_ref().take(HEAD).read_line(&mut head).ok()?;
    let mut data = Vec::new();
    from.take(FILE_BYTES + 1).read_to_end(&mut data).ok()?;
    Some((serde_json::from_str(&head).ok()?, data))
}

/// Send what waits, the oldest first, until `over`. Answers how many pictures went.
pub fn send(home: &Path, over: &dyn Fn() -> bool) -> usize {
    let off = || local::capture_off(home).unwrap_or(true);
    let root = home.join(FOLDER);
    if !root.exists() || off() || !super::machine::opened(home) {
        return 0;
    }
    // Only one process sends, or a picture would go twice.
    let Some(_alone) = alone(&root) else {
        return 0;
    };
    let mut sent = 0;
    for id in listed(&root).iter().filter(|id| is_name(id)) {
        let folder = folder(home, id);
        loop {
            if over() || off() {
                return sent;
            }
            let Some(next) = Next::of(&folder) else {
                break;
            };
            match next.send(home, id) {
                Ok(()) => sent += next.files.len(),
                Err(Fail::Refused { status: 429, .. }) if !over() => {
                    std::thread::sleep(BREATH);
                    continue;
                }
                // The next turn tries again.
                Err(_) => return sent,
            }
            for file in &next.files {
                let _ = remove_file(&folder.join(file));
            }
        }
        let _ = fs::remove_dir(&folder); // Only when it is empty.
    }
    sent
}

fn alone(root: &Path) -> Option<fs::File> {
    let mut options = crate::store::fileio::private();
    let file = options.create(true).truncate(false).write(true);
    let file = file.open(root.join(".lock")).ok()?;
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
        for name in listed(folder) {
            let file = folder.join(&name);
            let Some((about, data)) = read(&file) else {
                let _ = remove_file(&file); // Nothing can be made of it.
                continue;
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
                let title = one_line(&about.title, TITLE_CHARS);
                next.ready.push(Ready::of(made, title));
            }
        }
        next
    }

    fn send(&self, home: &Path, id: &str) -> super::host::Result<()> {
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
            call: self.about.call.clone(),
        };
        // The same message under the same ID: when the answer to an earlier try was lost,
        // the host says that it has it.
        let name = sha256(format!("looked\0{id}\0{}", self.files.join("\0")).as_bytes());
        let name = uuid::Builder::from_custom_bytes(name[..16].try_into().expect("16 bytes"));
        let name = name.into_uuid().to_string();
        match within(home, &me.noted(home), SECONDS, |chats| {
            let page = chats.page_of(id)?;
            let sent = chats.upload(&page.id, &self.ready)?;
            chats.shows(&page, "", &sent, Some((name.clone(), looked.clone())))
        }) {
            // It has a message of this ID.
            Err(fail) if fail.code() == "conflict" => Ok(()),
            done => done.map(|_| ()),
        }
    }
}
