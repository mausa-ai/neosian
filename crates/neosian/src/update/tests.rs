use super::*;
use crate::testing::Scratch;
use serde_json::Value;
use std::{collections::BTreeMap, fs, io::Read, net::TcpListener, thread};
use version::Version;

pub(super) fn installation(scratch: &Scratch) -> (Context, Value) {
    let root = scratch.path();
    let name = if cfg!(windows) {
        "neosian.exe"
    } else {
        "neosian"
    };
    scratch.plant(&format!("install dir/{name}"), "");
    let context = Context {
        home: root.into(),
        cwd: root.into(),
        executable: root
            .join(format!("install dir/{name}"))
            .display()
            .to_string(),
        env: BTreeMap::from([("AXOUPDATER_CONFIG_PATH".into(), root.display().to_string())]),
        directories: BTreeMap::new(),
    };
    let receipt = json!({"install_prefix": root.join("install dir"), "binaries": [name], "version": "1.2.3", "provider": {"source": "cargo-dist", "version": "0.32.0"}, "source": {"release_type": "github", "owner": "mausa-ai", "name": "neosian", "app_name": "neosian"}});
    scratch.plant("neosian-receipt.json", &receipt.to_string());
    (context, receipt)
}

/// A release as GitHub would give it out, signed with a key of the tests' own.
#[cfg(unix)]
pub(super) struct Published {
    key: signed::tests::Key,
    files: BTreeMap<String, Vec<u8>>,
    keys: [String; 2],
}

/// A tar archive that holds this program where a release has its own.
#[cfg(unix)]
fn packed(program: &str) -> Vec<u8> {
    let folder = fetch::ARCHIVE.trim_end_matches(".tar.xz");
    let mut head = [0_u8; 512];
    let mut put =
        |at: usize, text: &str| head[at..at + text.len()].copy_from_slice(text.as_bytes());
    put(0, &format!("{folder}/neosian"));
    put(100, "0000700");
    put(108, "0000000");
    put(116, "0000000");
    put(124, &format!("{:011o}", program.len()));
    put(136, "00000000000");
    put(148, "        0");
    put(257, "ustar\x0000");
    let sum: u32 = head.iter().map(|byte| u32::from(*byte)).sum();
    head[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    let mut made = [&head[..], program.as_bytes()].concat();
    made.resize(made.len().next_multiple_of(512) + 1024, 0);
    made
}

#[cfg(unix)]
impl Published {
    pub(super) fn new(version: &str, program: &str) -> Self {
        let key = signed::tests::Key::new();
        let made = Self {
            files: BTreeMap::from([(fetch::ARCHIVE.into(), packed(program))]),
            keys: [signed::tests::Key::new().public(), key.public()],
            key,
        };
        made.signed_at(version, "2026-01-01T00:00:00Z")
    }

    pub(super) fn signed_at(mut self, version: &str, at: &str) -> Self {
        self.files.remove(signed::NAME);
        let files = self
            .files
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()));
        let list = self.key.release(version, at, &files.collect::<Vec<_>>());
        self.files.insert(signed::NAME.into(), list);
        self
    }

    pub(super) fn get(&self, url: &str) -> io::Result<Option<Vec<u8>>> {
        Ok(self.files.get(url.rsplit('/').next().unwrap()).cloned())
    }

    pub(super) fn give<T>(&self, scratch: &Scratch, run: impl FnOnce(&Source) -> T) -> T {
        run(&Source {
            get: &|url| self.get(url),
            keys: [&self.keys[0], &self.keys[1]],
            folder: scratch.path().join("update"),
        })
    }
}

#[test]
fn release_order_and_the_fences() {
    let scratch = Scratch::new("update-fences");
    let (context, mut receipt) = installation(&scratch);
    let action = |v: &str, applying| {
        plan(
            "1.2.3",
            Version::parse(v).as_ref(),
            &context,
            applying,
            false,
        )
    };
    assert_eq!(action("1.2.3", true).action, "current");
    assert_eq!(action("1.1.0", true).action, "current");
    assert_eq!(action("1.2.4", false).action, "notify");
    let apply = action("1.2.4", true);
    assert_eq!(apply.action, "apply");
    let jump = action("2.0.0", true);
    assert_eq!(jump.action, "refuse");
    assert!(jump.line.contains("new major") && jump.line.ends_with("neosian update --major"));
    let next = Version::parse("2.0.0");
    assert_eq!(
        plan("1.2.3", next.as_ref(), &context, true, true).action,
        "apply"
    );
    assert!(action("1.3.0rc1", true).line.contains("pre-release"));
    assert_eq!(action("invalid", true).action, "unreachable");
    assert!(Version::parse("1.2.3rc9") < Version::parse("1.2.3"));
    assert_eq!(Version::parse("1.2.3-rc.9"), Version::parse("1.2.3rc9"));
    for bad in [
        "1.2",
        "1.2.3.4",
        "1.2.3rc",
        "1.2.3rc-1",
        "1.2.3-rc.",
        "1.2.3-rc.1.2",
        "1.2.3\n",
        "+1.2.3",
    ] {
        assert!(Version::parse(bad).is_none());
    }
    receipt["version"] = json!("1.2.3-rc.1");
    scratch.plant("neosian-receipt.json", &receipt.to_string());
    assert_eq!(
        plan(
            "1.2.3-rc.1",
            Version::parse("1.2.3").as_ref(),
            &context,
            true,
            false
        )
        .action,
        "apply"
    );
}

#[test]
fn receipt_ownership_prevents_updating_another_installation() {
    let scratch = Scratch::new("update-receipt");
    let (mut context, original) = installation(&scratch);
    assert!(receipt::owned(&context, "1.2.3").is_ok());
    for key in [
        "install_prefix",
        "version",
        "binaries",
        "source",
        "provider",
    ] {
        let mut receipt = original.clone();
        receipt[key] = json!("foreign");
        scratch.plant("neosian-receipt.json", &receipt.to_string());
        assert!(receipt::owned(&context, "1.2.3").is_err(), "{key}");
    }
    scratch.plant("neosian-receipt.json", &original.to_string());
    context
        .env
        .insert("NEOSIAN_INSTALL".into(), "container".into());
    let newer = Version::parse("1.2.4");
    let result = plan("1.2.3", newer.as_ref(), &context, true, false);
    assert_eq!(result.action, "refuse");
    assert!(
        result
            .line
            .ends_with("docker pull ghcr.io/mausa-ai/neosian:1.2.4")
    );
    fs::remove_file(scratch.path().join("neosian-receipt.json")).unwrap();
    context.env.remove("NEOSIAN_INSTALL");
    assert!(
        receipt::owned(&context, "1.2.3")
            .unwrap_err()
            .contains("no cargo-dist")
    );
    let result = plan("1.2.3", newer.as_ref(), &context, true, false);
    assert!(result.line.ends_with("https://neosian.com/install | sh"));
}

#[test]
fn only_a_published_release_for_this_system_qualifies() {
    let good = json!({"tag_name": "v1.2.4", "draft": false, "prerelease": false, "assets": [{"name": fetch::ARCHIVE}]});
    assert_eq!(check::release(&good).unwrap().to_string(), "1.2.4");
    for (key, value) in [
        ("draft", json!(true)),
        ("prerelease", json!(true)),
        ("assets", json!([])),
        ("tag_name", json!("v1.3.0rc1")),
    ] {
        let mut bad = good.clone();
        bad[key] = value;
        assert!(check::release(&bad).is_none());
    }
    assert!(check::release(&Value::Null).is_none());
}

#[test]
fn the_release_check_handles_http_errors_and_bad_data() {
    let good = json!({"tag_name": "v1.2.4", "draft": false, "prerelease": false, "assets": [{"name": fetch::ARCHIVE}]});
    let good = good.to_string();
    for (status, body) in [
        (200, "not JSON"),
        (503, "{}"),
        (200, "{}"),
        (302, "{}"),
        (200, &good),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let body = body.to_owned();
        let wanted = body.contains("tag_name");
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut buffer = [0; 4096];
            let count = socket.read(&mut buffer).unwrap();
            let request = String::from_utf8_lossy(&buffer[..count]).to_lowercase();
            assert!(
                request.contains("user-agent: neosian/")
                    && request.contains("accept: application/vnd.github+json")
            );
            write!(
                socket,
                "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        let result = latest(&url);
        assert_eq!(result.is_some(), wanted);
        server.join().unwrap();
    }
}

#[test]
fn a_config_that_cannot_be_read_updates_nothing() {
    let scratch = Scratch::new("update-mode");
    assert_eq!(mode(scratch.path()), "off");
    choose(scratch.path(), "auto").unwrap();
    assert_eq!(mode(scratch.path()), "auto");
    scratch.plant("config.toml", "[broken");
    assert_eq!(mode(scratch.path()), "off");
}

#[cfg(unix)]
fn ready(scratch: &Scratch) -> (Context, plan::Decision) {
    use std::os::unix::fs::PermissionsExt;
    let (context, _) = installation(scratch);
    scratch.plant("install dir/neosian", "#!/bin/sh\necho 'neosian v1.2.3'\n");
    fs::set_permissions(&context.executable, fs::Permissions::from_mode(0o700)).unwrap();
    let newer = Version::parse("1.2.4");
    let decision = plan("1.2.3", newer.as_ref(), &context, true, false);
    (context, decision)
}

#[cfg(unix)]
const NEXT: &str = "#!/bin/sh\necho 'neosian v1.2.4'\n";

/// Whether it is installed, or why not; the folder it needed is gone either way.
#[cfg(unix)]
fn installs(
    scratch: &Scratch,
    context: &Context,
    decision: &plan::Decision,
    published: &Published,
) -> Result<bool, String> {
    let result = published.give(scratch, |source| {
        install(decision, context, source, &mut |_| ())
    });
    assert!(!scratch.path().join("update").exists());
    result.map_err(|error| error.to_string())
}

#[cfg(unix)]
#[test]
fn only_what_was_signed_is_started() {
    let scratch = Scratch::new("update-signed");
    let (context, decision) = ready(&scratch);
    let ran = scratch.path().join("ran");
    let marked = format!("#!/bin/sh\ntouch '{}'\n", ran.display());
    for (name, why) in [
        (fetch::ARCHIVE, "not the file that was signed"),
        (signed::NAME, "not signed with"),
    ] {
        let mut published = Published::new("1.2.4", NEXT);
        let foreign = Published::new("1.2.4", &marked);
        if name == signed::NAME {
            published.files = foreign.files;
        } else {
            published
                .files
                .insert(name.into(), foreign.files[name].clone());
        }
        let words = installs(&scratch, &context, &decision, &published).unwrap_err();
        assert!(words.contains(why), "{name}: {words}");
        published.files.remove(name);
        let words = installs(&scratch, &context, &decision, &published).unwrap_err();
        assert!(
            name != signed::NAME || words.contains("not signed yet"),
            "{words}"
        );
        assert!(!ran.exists());
        assert!(
            fs::read_to_string(&context.executable)
                .unwrap()
                .contains("1.2.3")
        );
    }
    let good = Published::new("1.2.4", NEXT);
    assert_eq!(installs(&scratch, &context, &decision, &good), Ok(true));
    assert_eq!(fs::read_to_string(&context.executable).unwrap(), NEXT);
    // The receipt goes along, so the next update knows the installation.
    assert!(receipt::owned(&context, "1.2.4").is_ok());
    assert!(receipt::owned(&context, "1.2.3").is_err());
    // A plan from before it changed is not carried out.
    let words = installs(&scratch, &context, &decision, &good).unwrap_err();
    assert!(words.contains("does not describe this release"), "{words}");
}

#[cfg(unix)]
#[test]
fn a_release_that_does_not_start_never_takes_the_place() {
    for program in [
        "#!/bin/sh\nexit 1\n",
        "no program at all",
        "#!/bin/sh\necho 'neosian v1.2.5'\n",
    ] {
        let scratch = Scratch::new("update-unfit");
        let (context, decision) = ready(&scratch);
        let files = || {
            ["install dir/neosian", "neosian-receipt.json"]
                .map(|name| fs::read(scratch.path().join(name)).unwrap())
        };
        let before = files();
        let published = Published::new("1.2.4", program);
        let result = installs(&scratch, &context, &decision, &published);
        assert_eq!(result, Ok(false), "{program}");
        assert_eq!(files(), before);
        assert_eq!(
            unfit(&decision),
            "neosian 1.2.4 does not start here; you still have 1.2.3"
        );
    }
}

#[cfg(unix)]
#[test]
fn two_updates_do_not_meet_and_one_that_died_is_picked_up() {
    let scratch = Scratch::new("update-turn");
    let (context, decision) = ready(&scratch);
    let good = Published::new("1.2.4", NEXT);
    let other = apply::turn(&scratch.path().join("update.lock"))
        .unwrap()
        .unwrap();
    let words = good.give(&scratch, |source| {
        // What the other one unpacked stays as it is.
        scratch.plant("update/new/theirs", "");
        let result = install(&decision, &context, source, &mut |_| ());
        assert!(scratch.path().join("update/new/theirs").exists());
        result.unwrap_err().to_string()
    });
    assert!(words.contains("another update"), "{words}");
    drop(other);
    // It died before the new program was in its place: the old receipt counts.
    let holds = |version| receipt::owned(&context, version).is_ok();
    let owned = receipt::owned(&context, "1.2.3").unwrap();
    let newer = Version::parse("1.2.4").unwrap();
    owned.announce(&newer).unwrap();
    assert!(holds("1.2.3"));
    // And after it: the program that runs now is the one that was announced.
    assert!(holds("1.2.4"));
    assert!(!holds("1.2.5"));
    assert_eq!(installs(&scratch, &context, &decision, &good), Ok(true));
    assert!(holds("1.2.4") && !holds("1.2.3"));
}

/// The installer puts a link on the PATH. Up to 3.21.0 an update took its place, and the
/// next one refused.
#[cfg(unix)]
#[test]
fn an_update_goes_where_the_link_leads_and_puts_a_lost_one_back() {
    use std::os::unix::fs::symlink;
    for lost in [false, true] {
        let scratch = Scratch::new("update-link");
        let (mut context, _) = ready(&scratch);
        let program = scratch.path().join("install dir/neosian");
        let called = scratch.path().join(".local/bin/neosian");
        scratch.plant(".local/bin/neosian", "#!/bin/sh\n");
        if !lost {
            fs::remove_file(&called).unwrap();
            symlink(&program, &called).unwrap();
        }
        context.executable = called.display().to_string();
        for version in ["1.2.4", "1.2.5"] {
            let current = if version == "1.2.4" { "1.2.3" } else { "1.2.4" };
            let newer = Version::parse(version);
            let decision = plan(current, newer.as_ref(), &context, true, false);
            let body = format!("#!/bin/sh\necho 'neosian v{version}'\n");
            let good = Published::new(version, &body);
            assert_eq!(installs(&scratch, &context, &decision, &good), Ok(true));
            assert!(called.is_symlink());
            assert_eq!(
                called.canonicalize().unwrap(),
                program.canonicalize().unwrap()
            );
            assert_eq!(fs::read_to_string(&program).unwrap(), body);
        }
    }
    // A program that somebody else put there is not ours to replace.
    let scratch = Scratch::new("update-stranger");
    let (mut context, _) = ready(&scratch);
    scratch.plant("bin/neosian", "");
    context.executable = scratch.path().join("bin/neosian").display().to_string();
    let words = receipt::owned(&context, "1.2.3").unwrap_err();
    assert!(words.contains("another installation"));
}
