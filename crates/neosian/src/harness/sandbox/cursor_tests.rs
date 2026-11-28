//! A Cursor child's state and integration paths (X5b), inside a scratch
//! directory only: the roots, the chats directory and project entry, the
//! read denials, the trust check, and the refusal off macOS.

use std::ffi::OsString;
use std::path::Path;

use super::policy::{Rule, text};
use super::tests::{Fixture, SESSION, unset};
use super::*;

#[test]
fn the_chats_directory_and_project_name_are_cursors() {
    let dir = Path::new("/Users/person/work/app");
    let chats = cursor::chats(Path::new("/c"), dir);
    assert_eq!(
        chats,
        Path::new("/c/chats/ea5e120a24f433955facbd56b4d9e0d3")
    );
    assert_eq!(cursor::slug(dir), "Users-person-work-app");
    assert_eq!(cursor::slug(Path::new("/a b/é--c/")), "a-b-c");
}

#[test]
fn the_config_root_follows_cursors_order_and_stays_below_home() {
    let fixture = Fixture::new("cursor-roots");
    let home = fixture.path("home");
    let at = |pairs: Vec<(&'static str, OsString)>| {
        move |name: &str| {
            pairs
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.clone())
        }
    };
    let moved = OsString::from(fixture.path("home/cfg"));
    let xdg = OsString::from(fixture.path("home/xdg"));
    let both = at(vec![
        ("CURSOR_CONFIG_DIR", moved.clone()),
        ("XDG_CONFIG_HOME", xdg.clone()),
    ]);
    assert_eq!(
        cursor::config_root(&home, &both),
        Ok(fixture.path("home/cfg"))
    );
    let only_xdg = at(vec![("XDG_CONFIG_HOME", xdg)]);
    assert_eq!(
        cursor::config_root(&home, &only_xdg),
        Ok(fixture.path("home/xdg/cursor"))
    );
    assert_eq!(cursor::config_root(&home, &unset), Ok(home.join(".cursor")));
    let relative = at(vec![("CURSOR_CONFIG_DIR", OsString::from("rel"))]);
    assert!(cursor::config_root(&home, &relative).is_err());
    let away = at(vec![(
        "CURSOR_DATA_DIR",
        OsString::from(fixture.path("private")),
    )]);
    assert!(cursor::data_root(&home, &away).is_err());
    // Every child keeps every Cursor root unwritable.
    let data = at(vec![
        ("CURSOR_DATA_DIR", OsString::from(fixture.path("home/data"))),
        ("CURSOR_CONFIG_DIR", moved),
    ]);
    let policy = policy::build(&Inputs {
        agent: Agent::Codex,
        mode: Mode::Write,
        directory: &fixture.path("home/work"),
        private: &fixture.path("private"),
        home: &home,
        stores: &fixture.stores(),
        var: &data,
        session: None,
    })
    .unwrap();
    for root in ["home/.cursor", "home/cfg", "home/data"] {
        assert!(
            policy.roots.contains(&text(&fixture.path(root)).unwrap()),
            "{root}"
        );
    }
    let project = Rule::Subpath(text(&fixture.path("home/work/.cursor")).unwrap());
    assert!(policy.protect.contains(&project));
}

#[test]
fn a_cursor_child_writes_its_chats_and_reads_no_integration() {
    let fixture = Fixture::new("cursor-policy");
    let work = fixture.path("home/work");
    let chats = cursor::chats(&fixture.path("home/.cursor"), &work);
    let shown = text(&chats).unwrap();
    let continued = fixture
        .build(Agent::Cursor, Mode::ReadOnly, &unset)
        .unwrap();
    assert!(
        continued
            .state
            .contains(&Rule::Literal(format!("{shown}/{SESSION}")))
    );
    assert!(
        !continued
            .state
            .iter()
            .any(|r| matches!(r, Rule::Pattern(p) if p.contains("[^/]+$")))
    );
    let first = policy::build(&Inputs {
        agent: Agent::Cursor,
        mode: Mode::Write,
        directory: &work,
        private: &fixture.path("private"),
        home: &fixture.path("home"),
        stores: &fixture.stores(),
        var: &unset,
        session: None,
    })
    .unwrap();
    let project = fixture
        .path("home/.cursor/projects")
        .join(cursor::slug(&work));
    assert!(
        first
            .state
            .contains(&Rule::Literal(text(&project).unwrap()))
    );
    assert!(
        first
            .state
            .iter()
            .any(|r| matches!(r, Rule::Pattern(p) if p.ends_with("/[^/]+$")))
    );
    // The home directory's MCP file is hidden whatever CURSOR_CONFIG_DIR says.
    let moved = OsString::from(fixture.path("home/cfg"));
    let at = move |name: &str| (name == "CURSOR_CONFIG_DIR").then(|| moved.clone());
    let elsewhere = fixture.build(Agent::Cursor, Mode::ReadOnly, &at).unwrap();
    for hidden in [
        "home/.cursor/mcp.json",
        "home/cfg/mcp.json",
        "home/.cursor/plugins",
        "home/.claude/settings.json",
        "home/work/.cursor/mcp.json",
        "home/.cursor/hooks.json",
        "home/work/.claude/settings.local.json",
    ] {
        let place = text(&fixture.path(hidden)).unwrap();
        assert!(elsewhere.hidden.contains(&place), "{hidden}");
    }
    assert!(
        elsewhere
            .hidden
            .iter()
            .any(|p| p.ends_with("Cursor/hooks.json"))
    );
    let codex = fixture.build(Agent::Codex, Mode::ReadOnly, &unset).unwrap();
    assert!(!codex.hidden.iter().any(|p| p.contains("mcp.json")));
}

#[test]
fn trust_is_read_as_cursor_reads_it_and_a_cursor_child_needs_macos() {
    let fixture = Fixture::new("cursor-trust");
    let home = fixture.path("home");
    let work = fixture.path("home/work");
    std::fs::create_dir_all(work.join("sub")).unwrap();
    let projects = home.join(".cursor/projects");
    let mark = |dir: &Path| {
        let place = projects.join(cursor::slug(dir));
        std::fs::create_dir_all(&place).unwrap();
        std::fs::write(place.join(".workspace-trusted"), "{}").unwrap();
    };
    assert!(!cursor::trusted(&home, &unset, &work));
    mark(&home);
    assert!(
        !cursor::trusted(&home, &unset, &work),
        "home itself never counts"
    );
    mark(&work);
    assert!(cursor::trusted(&home, &unset, &work));
    assert!(
        cursor::trusted(&home, &unset, &work.join("sub")),
        "an ancestor counts"
    );
    let refused = presets(Agent::Cursor, &[], &work).unwrap_err();
    assert!(refused.contains("only on macOS"), "{refused}");
    assert_eq!(platform_for("linux"), Platform::Presets);
}
