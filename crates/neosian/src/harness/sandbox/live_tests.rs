//! What the live Cursor and Pi children needed beyond their source-derived
//! state (X7a): Cursor's worker socket and its directory as Cursor names
//! it, the claim lock a resumed chat takes, and the lock Pi takes on its
//! credential store to read it.

use std::path::Path;

use super::policy::{Rule, escape, text};
use super::tests::{Fixture, unset};
use super::*;

#[test]
fn cursors_worker_directory_is_named_as_cursor_names_it() {
    // Computed with Cursor 2026.11.22's own rule (paths.js `kL`).
    let data = Path::new("/Users/someone/.cursor");
    let long = Path::new(
        "/Users/someone/Documents/projects/neosian/record/x7a-2026-11-29/live/cursor-ro.MaF591",
    );
    let short = Path::new("/Users/someone/w");
    assert_eq!(
        super::cursor_run::worker_dir(data, Path::new("/t"), long),
        Path::new(
            "/Users/someone/.cursor/projects/Users-someone-Documents-projects-neosian-record-x7a-f6bf044"
        )
    );
    assert_eq!(
        super::cursor_run::worker_dir(data, Path::new("/t"), short),
        Path::new("/Users/someone/.cursor/projects/Users-someone-w")
    );
    let deep =
        Path::new("/Users/someone/a-data-directory-whose-projects-path-is-longer-than-83-chars");
    assert_eq!(
        super::cursor_run::worker_dir(deep, Path::new("/t"), short),
        deep.join("Users-someone-w"),
        "past 83 characters the projects directory is left out"
    );
    let deeper = Path::new(
        "/Users/someone/a-data-directory-name-that-is-longer-than-eighty-three-characters-xxxxxx",
    );
    assert_eq!(
        super::cursor_run::worker_dir(deeper, Path::new("/t"), short),
        Path::new("/t/.cursor/Users-someone-w"),
        "then the child's temporary directory"
    );
    let long_tmp = Path::new(
        "/var/folders/ab/cdefghijklmnopqrstuvwxyz0123/T/neosian-harness-41-0123456789abcdef0123456789abcdef",
    );
    assert_eq!(
        super::cursor_run::worker_dir(deeper, long_tmp, short),
        Path::new("/tmp/.cursor/Users-someone-w"),
        "and last /tmp"
    );
}

// A Cursor child exists on macOS alone, and the fixture's home is long only
// there (the temporary directory is short on Linux).
#[cfg(target_os = "macos")]
#[test]
fn a_cursor_child_writes_its_worker_socket_and_a_resumed_chat_its_claim_lock() {
    let fixture = Fixture::new("cursor-live");
    let first = fixture
        .build(Agent::Cursor, Mode::ReadOnly, &unset)
        .unwrap();
    // The fixture's home is long, so Cursor falls back to /tmp/.cursor.
    let fallback = Path::new("/tmp/.cursor")
        .canonicalize()
        .unwrap_or("/private/tmp/.cursor".into());
    let socket = |rule: &Rule| matches!(rule, Rule::Literal(p) if p.ends_with("/worker.sock") && p.starts_with(&*fallback.to_string_lossy()));
    assert!(first.state.iter().any(socket), "{:?}", first.state);
    assert!(
        first
            .state
            .contains(&Rule::Literal(text(&fallback).unwrap()))
    );
    // The fixture continues a chat: its claim lock below /tmp, and no other.
    let locks = std::path::PathBuf::from("/tmp")
        .canonicalize()
        .unwrap()
        .join(format!(
            "cursor-agent-persist-{}/claim-locks",
            super::cursor_run::root()
                .display()
                .to_string()
                .rsplit('-')
                .next()
                .unwrap()
        ));
    let lock = locks.join(format!("{}.lock", tests::SESSION));
    assert!(first.state.contains(&Rule::Subpath(text(&lock).unwrap())));
    let abandoned = format!(
        "^{}\\.abandoned-[0-9a-f]+(/.*)?$",
        escape(&text(&lock).unwrap())
    );
    assert!(first.state.contains(&Rule::Pattern(abandoned)));
    assert!(
        !first
            .state
            .iter()
            .any(|r| matches!(r, Rule::Subpath(p) if p.ends_with("claim-locks")))
    );
    assert_eq!(
        super::cursor_run::rules(&super::cursor_run::root(), "not-a-uuid"),
        Ok(Vec::new())
    );
}

#[test]
fn the_persistent_session_state_is_made_closed_and_refused_when_open() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new("cursor-persist");
    let root = fixture.path("persist");
    super::cursor_run::ready(&root).unwrap();
    for dir in [&root, &root.join("claim-locks"), &root.join("bindings")] {
        assert_eq!(dir.metadata().unwrap().permissions().mode() & 0o777, 0o700);
    }
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(super::cursor_run::ready(&root).is_err(), "open to others");
}

#[test]
fn a_pi_child_may_make_only_its_credential_stores_lock() {
    let fixture = Fixture::new("pi-live");
    let policy = fixture.build(Agent::Pi, Mode::ReadOnly, &unset).unwrap();
    let lock = fixture.path("home/.pi/agent/auth.json.lock");
    assert!(policy.state.contains(&Rule::Literal(text(&lock).unwrap())));
    assert!(
        !policy
            .state
            .iter()
            .any(|r| matches!(r, Rule::Literal(p) if p.ends_with("auth.json")))
    );
}
