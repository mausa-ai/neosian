//! The files that the person gave with a prompt (DESIGN §40.59). The browser
//! encrypted them, and the prompt it signed names their pieces, their keys and what
//! they have to be. So nobody between can read one that lies at the host, or put
//! another in its place. They are written where only this user reads them, in a folder
//! of this prompt, and the agent is told their paths. What they hold is never run and
//! never looked into here.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};

use super::signed_in;
use super::words::say;
use crate::chat::crypto::{Key, decrypt, key, labelled, sha256, unb64};
use crate::chat::host::{Fail, Host};
use crate::chat::people::one_line;
use crate::chat::picture::{FILE_BYTES, measured};
use crate::store::fileio::{private_mkdir, remove_tree, write_private};

const FOLDER: &str = "given";
/// Of one prompt, as the page takes them.
pub const MOST: usize = 10;
const ONE: u64 = 32 * 1024 * 1024;
const ALL: u64 = 64 * 1024 * 1024;
const PIECE: u64 = 1024 * 1024;
/// What encrypting adds to a piece.
const TAG: u64 = 16;
const NAME: usize = 100;
const SECONDS: u64 = 60;
const TRIES: u32 = 3;
/// A host that answers slowly does not hold up what comes after for longer.
const PATIENCE: Duration = Duration::from_secs(15 * 60);
/// An agent can come back to a file as long as this.
const STAYS: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// What Windows keeps for itself, with any ending.
const DEVICES: [&str; 8] = [
    "con", "prn", "aux", "nul", "com", "lpt", "conin$", "conout$",
];

/// One file as the signed prompt names it.
#[derive(Clone, Deserialize)]
pub struct File {
    name: String,
    bytes: u64,
    key: String,
    /// Of the whole file: the host passes on the key, so the key alone proves nothing.
    sha256: String,
    pieces: Vec<String>,
}

impl File {
    /// What a page shows of it until it is here.
    pub fn named(&self) -> Value {
        json!({"name": one_line(&self.name, NAME), "bytes": self.bytes})
    }
}

/// One that is on this computer now.
pub struct Saved {
    pub name: String,
    pub path: PathBuf,
    pub data: Vec<u8>,
}

impl Saved {
    pub fn is_picture(&self) -> bool {
        self.data.len() as u64 <= FILE_BYTES && measured(&self.data).is_some()
    }
}

/// Whether the page may give these together.
pub fn fits(files: &[File]) -> bool {
    let whole = |one: &File| {
        (1..=ONE).contains(&one.bytes) && one.pieces.len() as u64 == one.bytes.div_ceil(PIECE)
    };
    files.len() <= MOST
        && files.iter().all(whole)
        && files.iter().map(|one| one.bytes).sum::<u64>() <= ALL
}

fn is_id(text: &str) -> bool {
    text.len() == 36 && uuid::Uuid::try_parse(text).is_ok()
}

/// What a file is called here: never a way to another place, and nothing that hides.
fn named(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let plain = crate::chat::people::one_line(last, usize::MAX);
    let plain: String = plain
        .chars()
        .filter(|ch| !"<>:\"|?*".contains(*ch))
        .collect();
    let plain = plain.trim_matches(['.', ' ']);
    let (stem, end) = match plain.rsplit_once('.') {
        Some((stem, end)) if end.chars().count() <= 10 => (stem, format!(".{end}")),
        _ => (plain, String::new()),
    };
    let room = NAME - end.chars().count();
    let stem: String = stem.chars().take(room).collect();
    let stem = stem.trim();
    let first = stem.split('.').next().unwrap_or_default().to_lowercase();
    let first = first
        .trim()
        .trim_end_matches(|ch: char| ch.is_ascii_digit());
    match stem {
        "" => format!("file{end}"),
        _ if DEVICES.contains(&first) => format!("file-{stem}{end}"),
        _ => format!("{stem}{end}"),
    }
}

/// Another name where there is one of this name already. What counts as the same one the
/// disk knows: on a Mac `é` can be written in two ways, and capitals do not count.
fn apart(folder: &Path, name: String) -> String {
    let is_taken = |name: &str| folder.join(name).symlink_metadata().is_ok();
    if !is_taken(&name) {
        return name;
    }
    let (stem, end) = name.rsplit_once('.').unwrap_or((&name, ""));
    let dot = if end.is_empty() { "" } else { "." };
    (2..)
        .map(|n| format!("{stem}-{n}{dot}{end}"))
        .find(|name| !is_taken(name))
        .unwrap_or_default()
}

fn unsealed(key: &Key, account: &str, id: &str, n: u64, sealed: &[u8]) -> Option<Vec<u8>> {
    let mut nonce = [0; 12];
    nonce[4..].copy_from_slice(&n.to_be_bytes());
    let place = labelled("given", &[account.as_bytes(), id.as_bytes()]);
    decrypt(key, &nonce, &place, sealed).ok()
}

fn opened(host: &Host, account: &str, file: &File, until: Instant) -> Option<Vec<u8>> {
    let key = key(&file.key).ok()?;
    let mut all = Vec::with_capacity(usize::try_from(file.bytes).ok()?);
    for (n, id) in file.pieces.iter().enumerate() {
        if !is_id(id) || Instant::now() > until {
            return None;
        }
        let path = format!("files/{id}");
        let mut tries = 0;
        let sealed = loop {
            tries += 1;
            match host.get_bytes(&path, PIECE + TAG) {
                Ok(sealed) => break sealed,
                // Whether it ever comes is not known: the connection may be slow.
                Err(Fail::Unreachable) if tries < TRIES => {
                    std::thread::sleep(Duration::from_secs(1));
                }
                Err(_) => return None,
            }
        };
        all.extend(unsealed(&key, account, id, n as u64, &sealed)?);
    }
    let right = all.len() as u64 == file.bytes && unb64(&file.sha256).ok()? == sha256(&all);
    right.then_some(all)
}

fn folder(home: &Path, prompt: &str) -> Option<PathBuf> {
    is_id(prompt).then(|| home.join(FOLDER).join(prompt))
}

/// Fetch the files of `prompt`, write them and tell it. All of them or none: then nothing
/// stays. If nobody waits for them any more, nothing stays either.
pub fn bring(home: &Path, prompt: &str, files: &[File], tell: &Sender<Option<Vec<Saved>>>) {
    let signed = signed_in(home, SECONDS).ok();
    let fetched = signed
        .as_ref()
        .and_then(|signed| fetch(&signed.host, &signed.state.account.id, files));
    let saved = fetched.and_then(|all| write(&folder(home, prompt)?, all).ok());
    let came = saved.is_some();
    if tell.send(saved).is_err() || !came {
        drop_of(home, prompt);
    }
    // The host lets them go soon without this, so nobody waits for it.
    if let Some(signed) = signed.filter(|_| came) {
        for id in files.iter().flat_map(|file| &file.pieces) {
            let _ = signed.host.delete(&format!("files/{id}"));
        }
    }
}

fn fetch(host: &Host, account: &str, files: &[File]) -> Option<Vec<(String, Vec<u8>)>> {
    let until = Instant::now() + PATIENCE;
    let all = files.iter().map(|file| {
        let data = opened(host, account, file, until)?;
        Some((named(&file.name), data))
    });
    all.collect()
}

fn write(folder: &Path, files: Vec<(String, Vec<u8>)>) -> io::Result<Vec<Saved>> {
    remove_tree(folder)?;
    private_mkdir(folder)?;
    let all = files.into_iter().map(|(name, data)| {
        let name = apart(folder, name);
        let path = folder.join(&name);
        write_private(&path, |out| out.write_all(&data))?;
        Ok(Saved { name, path, data })
    });
    all.collect()
}

/// The agent never gets this prompt, so its files go.
pub fn drop_of(home: &Path, prompt: &str) {
    if let Some(folder) = folder(home, prompt) {
        let _ = remove_tree(&folder);
    }
}

/// What the agent reads: the person's words, then where the files are. The page knows
/// these lines by the sentence before them.
pub fn prompt(text: &str, saved: &[Saved]) -> String {
    let paths = saved
        .iter()
        .map(|one| one.path.to_string_lossy().into_owned());
    let paths = paths.collect::<Vec<_>>().join("\n");
    let parts = [
        text.trim_end().to_owned(),
        format!("{}\n{paths}", say("files")),
    ];
    let parts = parts.into_iter().filter(|part| !part.is_empty());
    parts.collect::<Vec<_>>().join("\n\n")
}

/// The files that a prompt names which the agent was given, as [`prompt`] wrote it. Only
/// what lies where neosian puts them is one.
pub fn of(home: &Path, prompt: &str) -> Vec<PathBuf> {
    let sentence = say("files");
    let lines = prompt.lines().collect::<Vec<_>>();
    let Some(at) = lines.iter().rposition(|line| *line == sentence) else {
        return vec![];
    };
    let all = lines[at + 1..].iter().map_while(|line| {
        let path = Path::new(line);
        let name = path
            .file_name()?
            .to_str()
            .filter(|name| named(name) == *name)?;
        let id = path.parent()?.file_name()?.to_str()?;
        Some(folder(home, id)?.join(name)).filter(|here| here == path)
    });
    all.take(MOST).collect()
}

/// Whoever signs in next must not find them.
pub fn forget(home: &Path) -> io::Result<()> {
    remove_tree(&home.join(FOLDER))
}

/// Let those go that are older than an agent comes back to.
pub fn tidy(home: &Path) {
    let all = std::fs::read_dir(home.join(FOLDER));
    for one in all.into_iter().flatten().flatten() {
        let changed = one.metadata().and_then(|of| of.modified());
        if changed.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > STAYS)) {
            let _ = remove_tree(&one.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Scratch;

    fn saved(folder: &Path, names: &[&str]) -> Vec<Saved> {
        let all = names.iter().map(|name| (named(name), vec![1]));
        write(folder, all.collect()).unwrap()
    }

    /// The page has the same example (remote-files.spec.ts).
    #[test]
    fn a_piece_is_opened_as_the_page_encrypts_it() {
        let account = "5e7b2bb3-0000-4000-8000-00000000000a";
        let id = "0b7c7f4e-0000-4000-8000-00000000000b";
        let sealed = unb64("Qb7a3DeRU3FgSnFJhcNZkoIyRC9XIfyGfNg6FtshDWY").unwrap();
        let key: Key = std::array::from_fn(|at| u8::try_from(at).unwrap());
        let open = |n, id| unsealed(&key, account, id, n, &sealed);
        assert_eq!(open(1, id).as_deref(), Some(&b"The second piece"[..]));
        // Another place in the file, or the ID of another piece: it is not that one.
        assert_eq!((open(0, id), open(1, account)), (None, None));
    }

    #[test]
    fn a_name_is_a_name_and_no_way() {
        let long = format!("{}.png", "x".repeat(300));
        for (given, here) in [
            ("sign-in page.png", "sign-in page.png"),
            ("../../.ssh/authorized_keys", "authorized_keys"),
            ("C:\\Windows\\win.ini", "win.ini"),
            (".zshrc", "zshrc"),
            ("..", "file"),
            ("", "file"),
            ("a\u{202e}gnp.exe", "agnp.exe"),
            ("line\nbreak.txt", "line break.txt"),
            ("COM1.txt", "file-COM1.txt"),
            ("nul", "file-nul"),
            ("COM1 .txt", "file-COM1.txt"),
            ("CONIN$", "file-CONIN$"),
            ("archive.tar.gz", "archive.tar.gz"),
            ("Übersicht März.pdf", "Übersicht März.pdf"),
        ] {
            assert_eq!(named(given), here, "{given}");
        }
        let short = named(&long);
        assert!(short.chars().count() == NAME && short.ends_with("x.png"));
        // What is cut short is still one that stays as it is.
        let cut = named(&format!("{} y", "x".repeat(NAME - 1)));
        assert_eq!((cut.len(), named(&cut)), (NAME - 1, cut));
    }

    #[test]
    fn two_of_one_name_stay_apart() {
        let scratch = Scratch::new("given-apart");
        let at = scratch.path().join("x");
        // Where a disk takes them for the same: capitals, and an accent written apart.
        let names = [
            "a.png",
            "A.png",
            "a.png",
            "b",
            "b",
            "\u{e9}.txt",
            "e\u{301}.txt",
        ];
        let all = names.iter().enumerate();
        let all = all.map(|(n, name)| (named(name), vec![u8::try_from(n).unwrap()]));
        let all = write(&at, all.collect()).unwrap();
        for (n, one) in all.iter().enumerate() {
            assert_eq!(
                std::fs::read(&one.path).unwrap(),
                [u8::try_from(n).unwrap()]
            );
        }
        assert_eq!(std::fs::read_dir(&at).unwrap().count(), names.len());
        // The same prompt once more begins with an empty folder.
        assert_eq!(saved(&at, &["a.png"])[0].name, "a.png");
        assert_eq!(std::fs::read_dir(&at).unwrap().count(), 1);
    }

    #[test]
    fn the_agent_reads_where_they_are() {
        let scratch = Scratch::new("given-words");
        let all = saved(&scratch.path().join("x"), &["a.png", "b.pdf"]);
        let paths = format!("{}\n{}", all[0].path.display(), all[1].path.display());
        let line = say("files");
        assert_eq!(prompt("Look\n", &all), format!("Look\n\n{line}\n{paths}"));
        assert_eq!(prompt(" ", &all), format!("{line}\n{paths}"));
    }

    #[test]
    fn a_prompt_names_only_what_neosian_put_there() {
        let scratch = Scratch::new("given-names");
        let home = scratch.path();
        let id = uuid::Uuid::new_v4().to_string();
        let all = saved(&folder(home, &id).unwrap(), &["a b.png", "c.pdf"]);
        let paths: Vec<_> = all.iter().map(|one| one.path.clone()).collect();
        let text = prompt("Look at these", &all);
        assert_eq!(of(home, &text), paths);
        assert_eq!(of(home, &format!("{text}\nAnd more words")), paths);
        assert!(of(home, "Look at these").is_empty());
        let line = say("files");
        for other in [
            "/etc/passwd".to_owned(),
            format!("{}/given/{id}/../../config.toml", home.display()),
            format!("{}/given/x/a.png", home.display()),
            format!("/elsewhere/given/{id}/a.png"),
            format!("{}/given/{id}/.hidden", home.display()),
        ] {
            assert!(of(home, &format!("{line}\n{other}")).is_empty(), "{other}");
        }
    }

    #[test]
    fn only_what_can_be_whole_fits() {
        let file = |bytes: u64, pieces: usize| File {
            name: "a".into(),
            bytes,
            key: String::new(),
            sha256: String::new(),
            pieces: vec![String::new(); pieces],
        };
        assert!(fits(&[]) && fits(&[file(1, 1), file(PIECE, 1), file(PIECE + 1, 2)]));
        assert!(fits(&[file(ONE, 32), file(ONE, 32)]));
        for wrong in [
            file(0, 0),
            file(PIECE, 2),
            file(PIECE + 1, 1),
            file(ONE + 1, 33),
        ] {
            assert!(!fits(&[wrong]));
        }
        assert!(!fits(&[file(ONE, 32), file(ONE, 32), file(1, 1)]));
        assert!(!fits(&vec![file(1, 1); MOST + 1]));
    }

    #[test]
    fn they_lie_where_only_this_user_reads_and_not_for_ever() {
        let scratch = Scratch::new("given");
        let home = scratch.path();
        let id = uuid::Uuid::new_v4().to_string();
        assert!(folder(home, "../x").is_none() && folder(home, "").is_none());
        let at = folder(home, &id).unwrap();
        let all = saved(&at, &["a.png"]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
            assert_eq!((mode(&at), mode(&all[0].path)), (0o700, 0o600));
        }
        tidy(home);
        assert!(all[0].path.exists());
        #[cfg(unix)]
        {
            let old = std::time::SystemTime::now() - STAYS - Duration::from_secs(5);
            std::fs::File::open(&at).unwrap().set_modified(old).unwrap();
            tidy(home);
            assert!(!at.exists());
        }
        forget(home).unwrap();
        assert!(!home.join(FOLDER).exists());
    }

    #[test]
    fn what_nobody_waits_for_does_not_stay() {
        let scratch = Scratch::new("given-gone");
        let (home, id) = (scratch.path(), uuid::Uuid::new_v4().to_string());
        saved(&folder(home, &id).unwrap(), &["a.png"]);
        let (tell, told) = std::sync::mpsc::channel();
        // Nobody is signed in here, so nothing can come.
        bring(home, &id, &[], &tell);
        assert!(told.recv().unwrap().is_none() && !folder(home, &id).unwrap().exists());
    }
}
