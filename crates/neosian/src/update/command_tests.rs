use super::*;
use clap::Parser;

#[derive(Parser)]
struct Command {
    #[command(flatten)]
    args: Update,
}

#[test]
fn preview_and_explicit_write_are_mutually_exclusive() {
    assert!(Command::try_parse_from(["update", "--check", "--write"]).is_err());
}

#[cfg(unix)]
#[test]
fn the_current_release_repairs_registrations_only_on_an_explicit_update() {
    use crate::testing::Scratch;
    use std::{fs, os::unix::fs::PermissionsExt};

    let scratch = Scratch::new("update-current");
    let (context, _) = tests::installation(&scratch);
    scratch.plant(
        "install dir/neosian",
        "#!/bin/sh\n[ \"$*\" = 'setup --refresh --json' ] || exit 3\necho '{\"success\":true}'\n",
    );
    fs::set_permissions(&context.executable, fs::Permissions::from_mode(0o700)).unwrap();
    let latest = version::Version::parse(crate::version::VERSION).unwrap();
    for (flag, expected) in [
        (None, json!({"success": true})),
        (Some("--check"), json!(null)),
    ] {
        let mut argv = vec!["update", "--json"];
        argv.extend(flag);
        let args = Command::try_parse_from(argv).unwrap().args;
        let mut out = vec![];
        let mut err = vec![];
        let code = tests::Published::new("1.2.4", "").give(&scratch, |source| {
            complete(
                &args,
                &context,
                Some(&latest),
                "off",
                source,
                &mut out,
                &mut err,
            )
        });
        assert_eq!(code.unwrap(), 0);
        let report: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(report["action"], "current");
        assert_eq!(report["refresh"], expected);
        assert_eq!(err.is_empty(), flag.is_some());
    }
}

#[cfg(unix)]
#[test]
fn explicit_updates_install_by_default_regardless_of_passive_policy() {
    use crate::testing::Scratch;
    use std::{fs, os::unix::fs::PermissionsExt};

    let current = crate::version::VERSION;
    let (base, patch) = current.rsplit_once('.').unwrap();
    let newer = format!("{base}.{}", patch.parse::<u64>().unwrap() + 1);
    let latest = version::Version::parse(&newer).unwrap();
    for policy in MODES {
        for flag in [None, Some("--write"), Some("--check")] {
            let scratch = Scratch::new("update-command");
            let (context, mut receipt) = tests::installation(&scratch);
            receipt["version"] = json!(current);
            scratch.plant("neosian-receipt.json", &receipt.to_string());
            scratch.plant("config.toml", &format!("[update]\nmode = '{policy}'\n"));
            scratch.plant(
                "install dir/neosian",
                &format!("#!/bin/sh\necho 'neosian v{current}'\n"),
            );
            fs::set_permissions(&context.executable, fs::Permissions::from_mode(0o700)).unwrap();
            let published = tests::Published::new(
                &newer,
                &format!(
                    "#!/bin/sh\n[ \"$1\" = version ] && echo 'neosian v{newer}' && exit\n\
                     [ \"$*\" = 'setup --refresh --json' ] && echo '{{\"success\":true}}'\n"
                ),
            );
            let mut argv = vec!["update", "--json"];
            argv.extend(flag);
            let args = Command::try_parse_from(argv).unwrap().args;
            let mut out = vec![];
            let mut err = vec![];
            let code = published.give(&scratch, |source| {
                let mode = mode(scratch.path());
                complete(
                    &args,
                    &context,
                    Some(&latest),
                    &mode,
                    source,
                    &mut out,
                    &mut err,
                )
            });
            assert_eq!(code.unwrap(), 0);
            let report: serde_json::Value = serde_json::from_slice(&out).unwrap();
            let preview = flag == Some("--check");
            assert_eq!(report["action"], if preview { "notify" } else { "apply" });
            let refresh = if preview {
                json!(null)
            } else {
                json!({"success": true})
            };
            assert_eq!(report["refresh"], refresh);
            assert_eq!(report["mode"], policy);
            let err = String::from_utf8(err).unwrap();
            if preview {
                assert_eq!(err, "");
            } else {
                assert!(err.starts_with("Refreshing existing registrations: "));
                assert!(err.ends_with(" setup --refresh --json\n"), "{err}");
            }
            let installed = fs::read_to_string(&context.executable).unwrap();
            assert!(installed.contains(if preview { current } else { &newer }));
            assert_eq!(mode(scratch.path()), policy);
        }
    }
}

#[cfg(unix)]
#[test]
fn a_person_sees_each_part_of_an_update_and_what_is_new() {
    use crate::look::{Style, View};
    use crate::testing::Scratch;
    use std::{fs, os::unix::fs::PermissionsExt};

    let current = crate::version::VERSION;
    let (base, patch) = current.rsplit_once('.').unwrap();
    let newer = format!("{base}.{}", patch.parse::<u64>().unwrap() + 1);
    let latest = version::Version::parse(&newer).unwrap();
    let seen = |program: &str, argv: &[&str], refresh: &str| {
        let scratch = Scratch::new("update-shown");
        let (context, mut receipt) = tests::installation(&scratch);
        receipt["version"] = json!(current);
        scratch.plant("neosian-receipt.json", &receipt.to_string());
        scratch.plant("install dir/neosian", "#!/bin/sh\n");
        fs::set_permissions(&context.executable, fs::Permissions::from_mode(0o700)).unwrap();
        let program =
            format!("#!/bin/sh\n[ \"$1\" = version ] && echo '{program}' && exit\n{refresh}\n");
        let args = Command::try_parse_from(argv).unwrap().args;
        let decision = plan(current, Some(&latest), &context, !args.check, args.major);
        let mut out = vec![];
        let code = tests::Published::new(&newer, &program).give(&scratch, |source| {
            let mut view = View::new(&mut out, Style::rich(60));
            shown::update(&args, &decision, &context, source, &mut view).unwrap()
        });
        (code, crate::look::read(&String::from_utf8(out).unwrap()))
    };
    let fine = format!("neosian v{newer}");
    assert_eq!(
        seen(&fine, &["update"], "echo 'ok Codex'"),
        (
            0,
            format!(
                "\
∩ neosian update

  {current}  →  {newer}

  ✓ Downloaded       0.0 MB
  ✓ Signature        it is from us
  ✓ Installed        {newer}
  ✓ Agents           connected

╭─ New ────────────────────────────────────────────────────╮
│  • Login asks nothing any more.                          │
│  • Run neosian doctor now and then.                      │
╰──────────────────────────────────────────────────────────╯

  Start your agents again when it suits you. Open ones keep
  working.

"
            )
        )
    );
    let (code, text) = seen("something else", &["update"], "");
    assert_eq!(code, 1);
    assert!(text.contains("That did not work") && text.contains("does not start here"));
    let (code, text) = seen(&fine, &["update"], "echo 'x Codex: refused'; exit 1");
    assert_eq!(code, 1);
    assert!(text.contains("  ! Agents ") && text.contains("x Codex: refused"));
    let (code, text) = seen(&fine, &["update", "--check"], "");
    assert_eq!(code, 0);
    assert!(text.contains(&format!("╭─ neosian {newer} is out ─")));
}
