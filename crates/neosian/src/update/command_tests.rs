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
        assert_eq!(
            complete(&args, &context, Some(&latest), "off", &mut out, &mut err).unwrap(),
            0
        );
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
            scratch.plant(
                "install dir/next",
                &format!(
                    "#!/bin/sh\n[ \"$1\" = version ] && echo 'neosian v{newer}' && exit\n\
                     [ \"$*\" = 'setup --refresh --json' ] && echo '{{\"success\":true}}'\n"
                ),
            );
            scratch.plant(
                "install dir/neosian-update",
                &format!(
                    "#!/bin/sh\n[ \"$1\" = --tag ] && [ \"$2\" = v{newer} ] || exit 8\n\
                     cp \"$(dirname \"$0\")/next\" \"$(dirname \"$0\")/neosian\"\n\
                     echo installed\n"
                ),
            );
            let mut argv = vec!["update", "--json"];
            argv.extend(flag);
            let args = Command::try_parse_from(argv).unwrap().args;
            let mut out = vec![];
            let mut err = vec![];
            assert_eq!(
                complete(
                    &args,
                    &context,
                    Some(&latest),
                    &mode(scratch.path()),
                    &mut out,
                    &mut err
                )
                .unwrap(),
                0
            );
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
                assert!(err.starts_with("installed\nRefreshing existing registrations: "));
                assert!(err.ends_with(" setup --refresh --json\n"), "{err}");
            }
            let installed = fs::read_to_string(&context.executable).unwrap();
            assert!(installed.contains(if preview { current } else { &newer }));
            assert_eq!(mode(scratch.path()), policy);
        }
    }
}
