//! Vibe's and Antigravity's state and integration paths (X6a), inside a
//! scratch directory only.

use std::path::Path;

use super::policy::{Rule, escape, text};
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
    })
}

#[test]
fn a_vibe_child_writes_only_its_private_home() {
    let fixture = Fixture::new("vibe-state");
    let home = fixture.path("vibe-home");
    let policy = first(&fixture, Agent::Vibe, Some(&home)).unwrap();
    let own = Rule::Subpath(text(&home).unwrap());
    assert!(policy.allow.contains(&own) && policy.state == [own]);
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

#[test]
fn an_agy_child_writes_new_conversations_and_reads_no_integration() {
    let fixture = Fixture::new("agy-state");
    let conversations = fixture.path("home/.gemini/antigravity-cli/conversations");
    std::fs::create_dir_all(&conversations).unwrap();
    std::fs::write(conversations.join("older.db"), "").unwrap();
    std::fs::write(conversations.join("mine.db"), "").unwrap();
    let older = Rule::Subpath(text(&conversations.join("older.db")).unwrap());
    let mine = Rule::Subpath(text(&conversations.join("mine.db")).unwrap());
    let policy = first(&fixture, Agent::Agy, None).unwrap();
    assert!(policy.protect.contains(&older) && policy.protect.contains(&mine));
    assert!(
        policy
            .state
            .iter()
            .any(|r| matches!(r, Rule::Pattern(p) if p.ends_with("/[^/]+$")))
    );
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
    // Continuing names its own conversation and keeps the others denied.
    let continued = policy::build(&Inputs {
        agent: Agent::Agy,
        mode: Mode::ReadOnly,
        directory: &fixture.path("home/work"),
        private: &fixture.path("private"),
        home: &fixture.path("home"),
        stores: &fixture.stores(),
        var: &unset,
        session: Some("mine"),
        child_home: None,
    })
    .unwrap();
    assert!(continued.protect.contains(&older) && !continued.protect.contains(&mine));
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
    let fixture = Fixture::new("muse-state");
    let session = "0a1b2c3d-4e5f-4789-abcd-ef0123456789";
    let policy = policy::build(&Inputs {
        agent: Agent::Muse,
        mode: Mode::Write,
        directory: &fixture.path("home/work"),
        private: &fixture.path("private"),
        home: &fixture.path("home"),
        stores: &fixture.stores(),
        var: &unset,
        session: Some(session),
        child_home: Some(&fixture.path("muse-home")),
    })
    .unwrap();
    let sessions = text(&fixture.path("home/.local/share/muse/sessions")).unwrap();
    let own = policy.state.iter().any(|r| matches!(r, Rule::Pattern(p) if p.contains(session) && p.starts_with(&format!("^{}", escape(&sessions)))));
    assert!(own && policy.state.contains(&Rule::Literal(sessions.clone())));
    assert!(
        !policy
            .state
            .iter()
            .any(|r| matches!(r, Rule::Subpath(p) if p.contains("muse-home"))),
        "its config home stays read-only"
    );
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
    let without = first(&fixture, Agent::Muse, None);
    assert!(
        without.is_err(),
        "a Muse child needs the session neosian named"
    );
}
