//! Unit tests for host/machine discovery of optional `feedback_endpoint`,
//! backwards compatibility, and same-origin enforcement.

use super::{Account, Discovery, Machine};
use crate::login::local::{self, Source, State};
use crate::store::fileio::private_mkdir;
use crate::testing::Scratch;
use serde_json::json;

const ORIGIN: &str = "https://cloud.neosian.com/api/v1/machine/host";

fn discovery_json(feedback: Option<&str>) -> serde_json::Value {
    let mut doc = json!({
        "host_format": 1,
        "name": "neosian",
        "device_authorization_endpoint": "https://cloud.neosian.com/api/v1/machine/device",
        "token_endpoint": "https://cloud.neosian.com/api/v1/machine/token",
        "machine_endpoint": "https://cloud.neosian.com/api/v1/machine/profiles",
        "revocation_endpoint": "https://cloud.neosian.com/api/v1/machine/logout",
        "scopes": ["state:read", "state:write"],
    });
    if let Some(url) = feedback {
        doc["feedback_endpoint"] = json!(url);
    }
    doc
}

fn sample_state(discovery_fb: Option<&str>, machine_fb: Option<&str>) -> State {
    let discovery: Discovery = serde_json::from_value(discovery_json(discovery_fb)).unwrap();
    State {
        login_format: 1,
        host: ORIGIN.into(),
        discovery,
        account: Account {
            id: "acct-1".into(),
            email: "user@neosian.test".into(),
        },
        device: None,
        state_url: "https://cloud.neosian.com/state".into(),
        logs_endpoint: None,
        feedback_endpoint: machine_fb.map(str::to_string),
        default_profile: Some("personal".into()),
        managed: ["personal".to_string()].into(),
        installed: Default::default(),
        projects: vec![],
        capture: false,
        notice: String::new(),
        etag: None,
        capabilities: None,
        refreshed_at: "2026-12-23T00:00:00Z".into(),
        refresh_after_seconds: 3600,
        credential_source: Source::File,
        credential_digest: "digest".into(),
        signed_out: false,
        imported: Default::default(),
    }
}

#[test]
fn discovery_parses_optional_feedback_endpoint_and_validates_origin() {
    let without: Discovery = serde_json::from_value(discovery_json(None)).unwrap();
    assert_eq!(without.feedback_endpoint, None);
    without.validate(ORIGIN).unwrap();

    let with: Discovery = serde_json::from_value(discovery_json(Some(
        "https://cloud.neosian.com/api/v1/feedback",
    )))
    .unwrap();
    assert_eq!(
        with.feedback_endpoint.as_deref(),
        Some("https://cloud.neosian.com/api/v1/feedback")
    );
    with.validate(ORIGIN).unwrap();

    for bad in [
        "https://evil.example/api/v1/feedback",
        "https://cloud.neosian.com:8443/api/v1/feedback",
        "http://cloud.neosian.com/api/v1/feedback",
        "https://user:pass@cloud.neosian.com/api/v1/feedback",
        "https://cloud.neosian.com/api/v1/feedback?next=evil",
        "https://cloud.neosian.com/api/v1/feedback#frag",
    ] {
        let doc: Discovery = serde_json::from_value(discovery_json(Some(bad))).unwrap();
        assert!(doc.validate(ORIGIN).is_err(), "must reject {bad}");
    }
}

#[test]
fn machine_document_parses_optional_feedback_endpoint() {
    let base = json!({
        "machine_format": 1,
        "account": {"id": "acct-1", "email": "user@neosian.test"},
        "state_url": "https://cloud.neosian.com/state",
        "default_profile": "personal",
        "profiles": {},
    });
    let absent: Machine = serde_json::from_value(base.clone()).unwrap();
    assert_eq!(absent.feedback_endpoint, None);

    let mut with_null = base.clone();
    with_null["feedback_endpoint"] = serde_json::Value::Null;
    let null_doc: Machine = serde_json::from_value(with_null).unwrap();
    assert_eq!(null_doc.feedback_endpoint, None);

    let mut with_url = base;
    with_url["feedback_endpoint"] = json!("https://cloud.neosian.com/api/v1/feedback");
    let present: Machine = serde_json::from_value(with_url).unwrap();
    assert_eq!(
        present.feedback_endpoint.as_deref(),
        Some("https://cloud.neosian.com/api/v1/feedback")
    );
}

#[test]
fn state_persists_feedback_endpoint_backwards_compatibly_and_rejects_cross_origin() {
    let old = sample_state(None, None);
    let encoded = toml::to_string(&old).unwrap();
    assert!(!encoded.contains("feedback_endpoint"));
    let decoded: State = toml::from_str(&encoded).unwrap();
    assert_eq!(decoded.feedback_endpoint(), None);

    let from_discovery = sample_state(Some("https://cloud.neosian.com/api/v1/feedback"), None);
    assert_eq!(
        from_discovery.feedback_endpoint(),
        Some("https://cloud.neosian.com/api/v1/feedback")
    );

    let both = sample_state(
        Some("https://cloud.neosian.com/api/v1/host-feedback"),
        Some("https://cloud.neosian.com/api/v1/profile-feedback"),
    );
    assert_eq!(
        both.feedback_endpoint(),
        Some("https://cloud.neosian.com/api/v1/profile-feedback")
    );

    let home = Scratch::new("login-feedback-state");
    private_mkdir(&home.path().join("login")).unwrap();
    local::write(home.path(), local::STATE, &both).unwrap();
    let loaded = local::state(home.path()).unwrap().unwrap();
    assert_eq!(
        loaded.feedback_endpoint(),
        Some("https://cloud.neosian.com/api/v1/profile-feedback")
    );

    let tampered = sample_state(None, Some("https://evil.example/api/v1/feedback"));
    local::write(home.path(), local::STATE, &tampered).unwrap();
    assert!(local::state(home.path()).is_err());
}
