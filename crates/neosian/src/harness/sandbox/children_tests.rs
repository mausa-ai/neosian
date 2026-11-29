//! Vibe's and Antigravity's state and integration paths (X6a), inside a
//! scratch directory only.

use std::path::Path;

use super::policy::{Rule, text};
use super::tests::{Fixture, unset};
use super::*;

fn first(fixture: &Fixture, agent: Agent, home: Option<&Path>) -> Result<Policy, String> {
    policy::build(&Inputs {
        agent,
        mode: Mode::Write,
        directory: &fixture.path("home/work"),
        private: &fixture.path("private"),
        home: &fixture.path("home"),
        stores: &fixture.stores(),
        var: &unset,
        session: None,
        child_home: home,
        session_dir: None,
    })
}

#[test]
fn a_vibe_child_writes_only_its_homes_logs() {
    // X6c U3: hooks.toml, config.toml and plugins are never writable.
    let fixture = Fixture::new("vibe-state");
    let home = fixture.path("vibe-home");
    let policy = first(&fixture, Agent::Vibe, Some(&home)).unwrap();
    let own = Rule::Subpath(text(&home.join("logs")).unwrap());
    assert!(policy.allow.contains(&own) && policy.state == [own]);
    assert!(!policy.allow.contains(&Rule::Subpath(text(&home).unwrap())));
    assert!(
        policy
            .roots
            .contains(&text(&fixture.path("home/.vibe")).unwrap())
    );
    assert!(
        first(&fixture, Agent::Vibe, None).is_err(),
        "no private home"
    );
    // The watcher takes only the home the server made, as it made it.
    std::fs::create_dir(&home).unwrap();
    assert!(vibe::validate("vibe", Some(&home), &fixture.path("private")).is_err());
}

fn agy(fixture: &Fixture, session: Option<&str>) -> Result<Policy, String> {
    policy::build(&Inputs {
        agent: Agent::Agy,
        mode: Mode::ReadOnly,
        directory: &fixture.path("home/work"),
        private: &fixture.path("private"),
        home: &fixture.path("home"),
        stores: &fixture.stores(),
        var: &unset,
        session,
        child_home: None,
        session_dir: None,
    })
}

#[test]
fn an_agy_child_writes_new_conversations_and_reads_no_integration() {
    let fixture = Fixture::new("agy-state");
    let conversations = fixture.path("home/.gemini/antigravity-cli/conversations");
    std::fs::remove_dir_all(&conversations).unwrap();
    let missing = first(&fixture, Agent::Agy, None).unwrap();
    let dir = Rule::Literal(text(&conversations).unwrap());
    assert!(missing.state.contains(&dir), "agy may make the directory");
    std::fs::create_dir_all(&conversations).unwrap();
    let mine = "0a1b2c3d-4e5f-4789-abcd-ef0123456789";
    std::fs::write(conversations.join("older.db"), "").unwrap();
    std::fs::write(conversations.join(format!("{mine}.db")), "").unwrap();
    let older = Rule::Subpath(text(&conversations.join("older.db")).unwrap());
    let own = Rule::Subpath(text(&conversations.join(format!("{mine}.db"))).unwrap());
    let policy = first(&fixture, Agent::Agy, None).unwrap();
    assert!(policy.protect.contains(&older) && policy.protect.contains(&own));
    assert!(!policy.state.contains(&dir), "nor the directory itself");
    let patterns: Vec<&str> = policy
        .state
        .iter()
        .filter_map(|r| {
            if let Rule::Pattern(p) = r {
                Some(p.as_str())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(patterns.len(), 4, "{patterns:?}");
    let named = |name: &str| {
        let path = conversations.join(name).display().to_string();
        patterns
            .iter()
            .any(|p| fancy_regex::Regex::new(p).unwrap().is_match(&path).unwrap())
    };
    assert!(named(&format!("{mine}.db")) && named("1a1b2c3d-4e5f-4789-abcd-ef0123456789.db-wal"));
    assert!(!named("older.db") && !named("notes.txt") && !named(&format!("{mine}.dbx")));
    let root = text(&fixture.path("home/.gemini/antigravity-cli")).unwrap();
    assert!(policy.roots.contains(&root));
    for hidden in [
        "home/.gemini/config/hooks.json",
        "home/.gemini/config/mcp_config.json",
        "home/.gemini/config/plugins",
        "home/work/.agents/hooks.json",
        "home/work/.agents/mcp_config.json",
        "home/.agents/plugins",
    ] {
        let place = text(&fixture.path(hidden)).unwrap();
        assert!(policy.hidden.contains(&place), "{hidden}");
    }
    // X6c U4: continuing writes its own file and journal names alone.
    let continued = agy(&fixture, Some(mine)).unwrap();
    let file = |suffix: &str| {
        Rule::Literal(text(&conversations.join(format!("{mine}.db{suffix}"))).unwrap())
    };
    assert_eq!(
        continued.state,
        ["", "-journal", "-wal", "-shm"].map(file).to_vec()
    );
    assert!(
        continued
            .protect
            .iter()
            .all(|r| !matches!(r, Rule::Subpath(p) if p.contains("conversations")))
    );
    for refused in [
        "older",
        "0A1B2C3D-4E5F-4789-ABCD-EF0123456789",
        "1a1b2c3d-4e5f-4789-abcd-ef0123456789",
    ] {
        assert!(agy(&fixture, Some(refused)).is_err(), "{refused}");
    }
    std::fs::hard_link(
        conversations.join(format!("{mine}.db")),
        fixture.path("private/twin"),
    )
    .unwrap();
    let twice = agy(&fixture, Some(mine)).unwrap_err();
    assert!(twice.contains("not a single regular file"), "{twice}");
    std::fs::remove_file(fixture.path("private/twin")).unwrap();
    std::os::unix::fs::symlink(
        conversations.join("older.db"),
        conversations.join(format!("{mine}.db-wal")),
    )
    .unwrap();
    assert!(
        agy(&fixture, Some(mine)).is_err(),
        "a journal name that is a link"
    );
    std::fs::remove_file(conversations.join(format!("{mine}.db-wal"))).unwrap();
    // A listing that fails refuses a first turn.
    use std::os::unix::fs::PermissionsExt;
    let closed = std::fs::Permissions::from_mode(0o300);
    std::fs::set_permissions(&conversations, closed).unwrap();
    let unlisted = first(&fixture, Agent::Agy, None);
    std::fs::set_permissions(&conversations, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(unlisted.unwrap_err().contains("could not list"));
    for n in 0..agy::CONVERSATIONS_NAMED {
        std::fs::write(conversations.join(format!("c{n}.db")), "").unwrap();
    }
    let refused = first(&fixture, Agent::Agy, None).unwrap_err();
    assert!(
        refused.contains("more than 2048 conversation files"),
        "{refused}"
    );
    let codex = fixture.build(Agent::Codex, Mode::ReadOnly, &unset).unwrap();
    assert!(!codex.hidden.iter().any(|p| p.contains("mcp_config.json")));
}

#[test]
fn off_macos_agy_is_refused_and_vibe_loses_the_store_credential() {
    let work = Path::new("/");
    let refused = presets(Agent::Agy, &[], work).unwrap_err();
    assert!(refused.contains("only on macOS"), "{refused}");
    let root = vec!["--root".to_string(), "/nonexistent/store".to_string()];
    let Ok(Launch::Presets { unset }) = presets(Agent::Vibe, &root, work) else {
        panic!("a Vibe child off macOS")
    };
    assert!(unset.iter().any(|name| name == "NEOSIAN_CLIENT_TOKEN"));
}

#[test]
fn a_muse_child_writes_only_its_own_session_directory() {
    // X6c U5: the directory is made and checked outside the child, which
    // writes inside it and not in sessions/ or the date directories.
    let fixture = Fixture::new("muse-state");
    let session = "0a1b2c3d-4e5f-4789-abcd-ef0123456789";
    let home = fixture.path("home");
    let made = muse::make(&home, &unset, session).unwrap();
    let sessions = fixture.path("home/.local/share/muse/sessions");
    assert_eq!(
        made.parent()
            .unwrap()
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .parent(),
        Some(sessions.as_path())
    );
    assert!(made.ends_with(session) && made.is_dir());
    assert_eq!(
        muse::validate(&home, &unset, &made, session),
        Ok(made.clone())
    );
    let policy = policy::build(&Inputs {
        agent: Agent::Muse,
        mode: Mode::Write,
        directory: &fixture.path("home/work"),
        private: &fixture.path("private"),
        home: &home,
        stores: &fixture.stores(),
        var: &unset,
        session: Some(session),
        child_home: Some(&fixture.path("muse-home")),
        session_dir: Some(&made),
    })
    .unwrap();
    assert_eq!(policy.state, [Rule::Subpath(text(&made).unwrap())]);
    for root in [
        "home/.local/share/muse",
        "home/.config/muse",
        "home/Library/Application Support/Muse",
    ] {
        assert!(
            policy.roots.contains(&text(&fixture.path(root)).unwrap()),
            "{root}"
        );
    }
    assert!(
        first(&fixture, Agent::Muse, None).is_err(),
        "no session directory"
    );
    assert!(muse::make(&home, &unset, session).is_err(), "made once");
    let day = made.parent().unwrap();
    let other = "1a1b2c3d-4e5f-4789-abcd-ef0123456789";
    std::fs::create_dir(day.join(other)).unwrap();
    for (dir, named) in [
        (day.join(other), session),
        (day.to_path_buf(), session),
        (sessions.join(format!("2026/1/01/{session}")), session),
        (day.join("not-a-uuid"), "not-a-uuid"),
    ] {
        assert!(
            muse::validate(&home, &unset, &dir, named).is_err(),
            "{dir:?}"
        );
    }
    let moved = fixture.path("private/elsewhere");
    std::fs::rename(&made, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &made).unwrap();
    assert!(
        muse::validate(&home, &unset, &made, session).is_err(),
        "a link"
    );
}
