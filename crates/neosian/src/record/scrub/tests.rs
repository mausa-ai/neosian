use serde_json::json;

use super::*;

#[test]
fn scrubs_pem_private_key_blocks() {
    let rsa = "before\n-----BEGIN RSA PRIVATE KEY-----\nMIIEpAIBAAKCAQEAtoken\nabc123==\n-----END RSA PRIVATE KEY-----\nafter";
    let (out, n) = scrub_text(rsa);
    assert_eq!(n, 1);
    assert_eq!(out, "before\n[REDACTED:private_key]\nafter");

    let pkcs8 = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIE\n-----END PRIVATE KEY-----";
    let (out, n) = scrub_text(pkcs8);
    assert_eq!(n, 1);
    assert_eq!(out, "[REDACTED:private_key]");

    let openssh = "-----BEGIN OPENSSH PRIVATE KEY-----\nbody\n-----END OPENSSH PRIVATE KEY-----";
    let (out, n) = scrub_text(openssh);
    assert_eq!(n, 1);
    assert_eq!(out, "[REDACTED:private_key]");
}

#[test]
fn scrubs_all_known_token_prefixes() {
    let cases = [
        (
            "key=sk-ant-api03-1234567890abcdefXYZ",
            "key=[REDACTED:anthropic_key]",
        ),
        ("sk-proj-1234567890abcdefghij", "[REDACTED:api_key]"),
        ("sk-live-1234567890abcdefghij", "[REDACTED:api_key]"),
        ("sk_live_1234567890abcdefghij", "[REDACTED:api_key]"),
        ("rk_live_1234567890abcdefghij", "[REDACTED:api_key]"),
        ("sk_test_1234567890abcdefghij", "[REDACTED:api_key]"),
        ("ghp_1234567890abcdefghij123456", "[REDACTED:github_token]"),
        ("gho_1234567890abcdefghij123456", "[REDACTED:github_token]"),
        ("ghu_1234567890abcdefghij123456", "[REDACTED:github_token]"),
        ("ghs_1234567890abcdefghij123456", "[REDACTED:github_token]"),
        ("ghr_1234567890abcdefghij123456", "[REDACTED:github_token]"),
        (
            "github_pat_11AAAAAA_0123456789abcdef",
            "[REDACTED:github_token]",
        ),
        (
            "aws AKIAIOSFODNN7EXAMPLE here",
            "aws [REDACTED:aws_key] here",
        ),
        (
            "xoxb-1234567890-1234567890123-abcdef",
            "[REDACTED:slack_token]",
        ),
        (
            "xoxp-1234567890-1234567890123-abcdef",
            "[REDACTED:slack_token]",
        ),
        (
            "xoxa-1234567890-1234567890123-abcdef",
            "[REDACTED:slack_token]",
        ),
        (
            "xoxr-1234567890-1234567890123-abcdef",
            "[REDACTED:slack_token]",
        ),
        (
            "xoxs-1234567890-1234567890123-abcdef",
            "[REDACTED:slack_token]",
        ),
        (
            "AIzaSyDaGmWKa4JsXZ-HjGw7ISLn_3namBGewQe",
            "[REDACTED:google_api_key]",
        ),
        ("hf_AbCdEfGhIjKlMnOpQrStUvWx", "[REDACTED:hf_token]"),
        ("npm_1234567890abcdefghij1234", "[REDACTED:npm_token]"),
        ("tok_abcdefghijklmnop1234", "[REDACTED:api_token]"),
    ];
    for (input, expected) in cases {
        let (out, count) = scrub_text(input);
        assert_eq!((out.as_str(), count), (expected, 1), "input={input}");
    }
}

#[test]
fn scrubs_bearer_headers_jwts_and_credentialed_uris() {
    let bearer =
        "curl -H \"Authorization: Bearer super_secret_token_987654321\" https://api.example.com";
    let (out, n) = scrub_text(bearer);
    assert_eq!(n, 1);
    assert_eq!(
        out,
        "curl -H \"Authorization: Bearer [REDACTED:bearer_token]\" https://api.example.com"
    );

    let jwt = "token=eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c";
    let (out, n) = scrub_text(jwt);
    assert_eq!(n, 1);
    assert_eq!(out, "token=[REDACTED:jwt]");

    for (uri, expected) in [
        (
            "postgres://admin:s3cr3tpass@db.example.com:5432/app",
            "postgres://admin:[REDACTED:password]@db.example.com:5432/app",
        ),
        (
            "postgresql://u:p4ssw0rd@localhost/db",
            "postgresql://u:[REDACTED:password]@localhost/db",
        ),
        (
            "redis://default:myredispass@cache.internal:6379/0",
            "redis://default:[REDACTED:password]@cache.internal:6379/0",
        ),
        (
            "mongodb+srv://app:topsecret99@cluster.mongodb.net/prod",
            "mongodb+srv://app:[REDACTED:password]@cluster.mongodb.net/prod",
        ),
        (
            "https://deploy:gh_secret_123@git.example.com/repo.git",
            "https://deploy:[REDACTED:password]@git.example.com/repo.git",
        ),
    ] {
        let (out, n) = scrub_text(uri);
        assert_eq!((out.as_str(), n), (expected, 1), "uri={uri}");
    }
}

#[test]
fn scrubs_env_and_shell_secret_assignments() {
    let dotenv = concat!(
        "APP_NAME=neosian-cloud\n",
        "OPENAI_API_KEY=plainsecretvalue1234\n",
        "export DB_PASSWORD=\"superSecret99!\"\n",
        "  STRIPE_SECRET_KEY='whsec_live_123456789'\n",
        "DATABASE_URL=postgres://user:pass1234@db.local/app\n",
        "JWT_TOKEN=abcdef1234567890 # inline comment\n",
    );
    let (out, n) = scrub_text(dotenv);
    assert_eq!(n, 5);
    assert_eq!(
        out,
        concat!(
            "APP_NAME=neosian-cloud\n",
            "OPENAI_API_KEY=[REDACTED:env_secret]\n",
            "export DB_PASSWORD=[REDACTED:env_secret]\n",
            "  STRIPE_SECRET_KEY=[REDACTED:env_secret]\n",
            "DATABASE_URL=[REDACTED:env_secret]\n",
            "JWT_TOKEN=[REDACTED:env_secret] # inline comment\n",
        )
    );
}

#[test]
fn avoids_false_positives_on_prose_code_urls_and_placeholders() {
    let benign = [
        "Normal prose with UTF-8 café and emojis.",
        "https://cloud.neosian.com/docs/getting-started?tab=cli",
        "postgres://localhost:5432/neosian",
        "postgres://user:<password>@localhost:5432/neosian",
        "postgres://user:${DB_PASS}@localhost:5432/neosian",
        "Authorization: Bearer <token>",
        "Authorization: Bearer ...",
        "Authorization: Bearer short",
        "tok_fixture_not-a-secret_12345678",
        "sk-ant-short",
        "AKIA12345",
        "AKIAIOSFODNN7EXAMPLEEXTRA",
        "my_AKIAIOSFODNN7EXAMPLE",
        "let api_token = fetch_token();",
        "OPENAI_API_KEY=<your-api-key>",
        "OPENAI_API_KEY=your_openai_api_key_here",
        "DB_PASSWORD=changeme_now",
        "AUTH_SECRET=example_secret_value",
        "API_TOKEN=dummy_token_value",
        "APP_SECRET=$RUNTIME_SECRET",
        "APP_TOKEN=${RUNTIME_TOKEN}",
        "USE_TOKEN=true",
        "MY_TOKEN=get_token()",
        "-----BEGIN RSA PRIVATE KEY----- is a PEM header",
    ];
    for text in benign {
        let (out, n) = scrub_text(text);
        assert_eq!((out.as_str(), n), (text, 0), "false positive on: {text}");
    }
}

#[test]
fn scrubs_nested_json_values_and_spool_records() {
    let mut payload = json!({
        "kind": "tool",
        "id": "toolu_0123456789abcdef",
        "name": "Bash",
        "input": {
            "command": "curl -H 'Authorization: Bearer my_very_long_bearer_secret_value_123' https://api.test",
            "nested": ["ghp_1234567890abcdefghij123456", 42, true]
        },
        "response": "DB_PASSWORD=realpassword99\nok"
    });
    let count = scrub_record(payload.as_object_mut().unwrap());
    assert_eq!(count, 3);
    assert_eq!(payload["id"], "toolu_0123456789abcdef");
    assert_eq!(
        payload["input"]["command"],
        "curl -H 'Authorization: Bearer [REDACTED:bearer_token]' https://api.test"
    );
    assert_eq!(payload["input"]["nested"][0], "[REDACTED:github_token]");
    assert_eq!(payload["response"], "DB_PASSWORD=[REDACTED:env_secret]\nok");
}
