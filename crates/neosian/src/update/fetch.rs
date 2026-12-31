//! Loads a release and checks it before anything of it is used.

use super::{apply::Step, check, signed, version::Version};
use crate::store::fileio;
use std::{
    fs, io,
    path::PathBuf,
    process::{Command, Stdio},
    time::Duration,
};

/// A program with its libraries is far smaller.
const LIMIT: u64 = 200 * 1024 * 1024;
const PROGRAM: &str = if cfg!(windows) {
    "neosian.exe"
} else {
    "neosian"
};
/// The package of a release for the system this neosian was built for.
pub const ARCHIVE: &str = if cfg!(windows) {
    "neosian-x86_64-pc-windows-msvc.zip"
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    "neosian-aarch64-apple-darwin.tar.xz"
} else if cfg!(target_os = "macos") {
    "neosian-x86_64-apple-darwin.tar.xz"
} else if cfg!(target_arch = "aarch64") {
    "neosian-aarch64-unknown-linux-gnu.tar.xz"
} else {
    "neosian-x86_64-unknown-linux-gnu.tar.xz"
};

/// Where releases come from, whose signature counts, and where to keep them meanwhile.
pub struct Source<'a> {
    pub get: &'a dyn Fn(&str) -> io::Result<Option<Vec<u8>>>,
    pub keys: [&'a str; 2],
    pub folder: PathBuf,
}

/// The file of a release under this address, or none if the release has none.
pub fn load(url: &str) -> io::Result<Option<Vec<u8>>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(600)))
        .build()
        .into();
    let found = agent
        .get(url)
        .header("User-Agent", concat!("neosian/", env!("CARGO_PKG_VERSION")))
        .call();
    match found {
        Ok(mut answer) => {
            let body = answer.body_mut().with_config().limit(LIMIT).read_to_vec();
            body.map(Some).map_err(io::Error::other)
        }
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(error) => Err(io::Error::other(error)),
    }
}

/// Where the files of a release are.
pub fn address(version: &Version, name: &str) -> String {
    let host = check::elsewhere().unwrap_or("https://github.com".into());
    format!("{host}/mausa-ai/neosian/releases/download/v{version}/{name}")
}

impl Source<'_> {
    /// The signed list of a release.
    pub fn signed(&self, version: &Version) -> io::Result<signed::Signed> {
        let raw = (self.get)(&address(version, signed::NAME))?;
        let raw = raw.ok_or_else(|| {
            io::Error::other(format!(
                "neosian {version} is out but not signed yet; try again later"
            ))
        })?;
        signed::Signed::read(&raw, version, &self.keys).map_err(io::Error::other)
    }

    /// The program of a release, checked and unpacked in the folder.
    pub fn program(
        &self,
        version: &Version,
        signed: &signed::Signed,
        told: &mut dyn FnMut(Step),
    ) -> io::Result<PathBuf> {
        let bytes = (self.get)(&address(version, ARCHIVE))?
            .filter(|bytes| signed.holds(ARCHIVE, bytes))
            .ok_or_else(|| {
                io::Error::other(format!("{ARCHIVE} is not the file that was signed"))
            })?;
        told(Step::Checked(bytes.len(), signed));
        // What a process left here that did not come to its end.
        self.clear();
        let unpacked = self.folder.join("new");
        fileio::private_mkdir(&unpacked)?;
        let archive = self.folder.join(ARCHIVE);
        fs::write(&archive, bytes)?;
        let said = Command::new(tar())
            .arg("-xof")
            .arg(&archive)
            .arg("-C")
            .arg(&unpacked)
            .stdin(Stdio::null())
            .output()?;
        if !said.status.success() {
            let why = String::from_utf8_lossy(&said.stderr);
            return Err(io::Error::other(format!(
                "{ARCHIVE} cannot be unpacked: {}",
                why.trim()
            )));
        }
        let folder = ARCHIVE.trim_end_matches(".tar.xz").trim_end_matches(".zip");
        [unpacked.join(PROGRAM), unpacked.join(folder).join(PROGRAM)]
            .into_iter()
            .find(|program| program.is_file())
            .ok_or_else(|| io::Error::other(format!("{ARCHIVE} holds no neosian")))
    }

    pub fn clear(&self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// Windows has one of its own that reads its zip files, and Git may bring another
/// that does not.
fn tar() -> PathBuf {
    if cfg!(windows) {
        let system = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        PathBuf::from(system).join("System32").join("tar.exe")
    } else {
        "tar".into()
    }
}
