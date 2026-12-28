use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use super::net::probe_http;
use super::{Doctor, collect, render_bundle};
use crate::clients::context::Context;
use crate::testing::Scratch;

fn local_context(dir: &std::path::Path) -> Context {
    let mut context = Context::new().unwrap();
    context.cwd = dir.to_path_buf();
    context.home = dir.to_path_buf();
    context.env.insert("PATH".into(), String::new());
    context
}

#[test]
fn doctor_checks_clean_local_home_and_offline_mode() {
    let scratch = Scratch::new("doctor-clean");
    let home = scratch.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let context = local_context(scratch.path());
    let args = Doctor {
        profile: None,
        at: vec![],
        offline: true,
        json: false,
        bundle: false,
    };
    let checks = collect(&args, &context, &home, None);
    let off: Vec<_> = checks.iter().filter(|c| c.status == "off").collect();
    assert_eq!(checks.len() - off.len(), 6);
    assert_eq!(
        off.iter().map(|c| c.name).collect::<Vec<_>>(),
        ["waking", "updates"]
    );
    assert_eq!(checks[0].name, "binary");
    assert_eq!(checks[0].status, "ok");
    assert_eq!(checks[1].name, "login");
    assert_eq!(checks[1].status, "ok");
    assert_eq!(checks[2].name, "endpoint");
    assert_eq!(checks[2].status, "skip");
    assert_eq!(checks[3].name, "workspace");
    assert_eq!(checks[3].status, "ok");
    assert_eq!(checks[4].name, "agents");
    assert_eq!(checks[4].status, "warn");
    assert_eq!(checks[5].name, "spool");
    assert_eq!(checks[5].status, "ok");
}

#[test]
fn doctor_probes_live_http_endpoint_and_reports_status_and_latency() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        for status in ["200 OK", "401 Unauthorized"] {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 512];
            let _ = stream.read(&mut buf);
            let body = "{}";
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });

    let ok = probe_http(&format!("http://{addr}/health"), None, &addr.to_string());
    assert_eq!(ok.status, "ok");
    assert!(ok.latency_ms.is_some());

    let unauth = probe_http(
        &format!("http://{addr}/v1/capabilities"),
        Some("super_secret_bearer_token_should_never_leak"),
        &addr.to_string(),
    );
    assert_eq!(unauth.status, "fail");
    assert_eq!(unauth.code.as_deref(), Some("http_401"));
    assert!(!unauth.summary.contains("super_secret_bearer_token"));

    server.join().unwrap();
}

#[test]
fn doctor_bundle_is_content_free_and_excludes_secrets_and_memory() {
    let scratch = Scratch::new("doctor-bundle");
    let home = scratch.path().join("home");
    std::fs::create_dir_all(home.join("spool/held/conv-1")).unwrap();
    // Plant sensitive-looking data in memory, config, and held spool to prove
    // none of it ever enters the bundle.
    std::fs::write(
        home.join("config.toml"),
        "secret = \"sk-ant-api03-SUPERSECRET1234567890\"\n",
    )
    .unwrap();
    std::fs::write(
        home.join("spool/held/conv-1/1.jsonl"),
        "{\"kind\":\"prompt\",\"text\":\"CONFIDENTIAL_PROMPT_CANARY\"}\n",
    )
    .unwrap();
    std::fs::write(
        home.join("spool/held/conv-1/1.reason"),
        "{\"reason\":\"refused\",\"status\":400,\"message\":\"RAW_SERVER_BODY_CANARY\"}\n",
    )
    .unwrap();
    let context = local_context(scratch.path());
    let args = Doctor {
        profile: None,
        at: vec![],
        offline: true,
        json: false,
        bundle: true,
    };
    let checks = collect(&args, &context, &home, None);
    assert_eq!(checks[5].status, "warn");
    assert_eq!(checks[5].code.as_deref(), Some("turns_held"));

    let mut buf = Vec::new();
    render_bundle(&checks, "standalone", true, &mut buf).unwrap();
    let text = String::from_utf8(buf).unwrap();
    assert!(
        text.contains("--- neosian doctor bundle (content-free) ---"),
        "{text}"
    );
    assert!(text.contains("code=turns_held"), "{text}");
    assert!(!text.contains("SUPERSECRET"));
    assert!(!text.contains("CONFIDENTIAL_PROMPT_CANARY"));
    assert!(!text.contains("RAW_SERVER_BODY_CANARY"));
    assert!(!text.contains(&scratch.path().display().to_string()));
}
