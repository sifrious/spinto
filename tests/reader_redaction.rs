//! The payload policy every payload, error and attribute value passes through.

use std::collections::BTreeMap;

use serde_json::json;
use spinto::SpintoConfig;
use spinto::contracts::Known;
use spinto::workflows::redaction::{
    Names, PayloadMode, PayloadPolicy, REDACTED, first_line, redact_text,
};

fn config(payloads: &str, redact_keys: &[&str], payload_limit: usize) -> SpintoConfig {
    SpintoConfig {
        path: "/spinto".into(),
        enabled: true,
        payloads: payloads.into(),
        redact_keys: redact_keys.iter().map(|key| (*key).to_owned()).collect(),
        payload_limit,
        poll_seconds: 5,
        mcp_token: None,
        ..SpintoConfig::default()
    }
}

fn shown(policy: &PayloadPolicy, stored: &str) -> spinto::contracts::RedactedJson {
    match policy.payload(stored) {
        Known::Value { value } => value,
        other => panic!("the payload is shown: {other:?}"),
    }
}

#[test]
fn the_onboarding_input_hides_its_billing_token_and_keeps_the_email() {
    let policy = PayloadPolicy::default();
    let stored = r#"{"customer_id":3,"email":"ada@example.com","billing_token":"tok_live_demo_3_secret","plan":"team"}"#;
    let payload = shown(&policy, stored);

    assert_eq!(
        payload.json,
        json!({"customer_id": 3, "email": "ada@example.com", "billing_token": REDACTED, "plan": "team"})
    );
    assert_eq!(payload.redacted_paths, ["/billing_token"]);
    assert!(!payload.truncated);
    assert_eq!(payload.bytes, stored.len());
}

#[test]
fn secret_keys_match_anywhere_in_the_name_and_in_any_case() {
    let policy = PayloadPolicy::default();
    for key in [
        "password",
        "DB_PASSWORD",
        "passwd",
        "client_secret",
        "accessToken",
        "API_KEY",
        "apikey",
        "key",
        "stripe_key",
        "signing-key",
        "publicKey",
        "Authorization",
        "auth_header",
        "cookie",
        "session_id",
        "credentials",
        "private_note",
        "card_number",
        "cvv",
        "cvc2",
        "iban",
        "ssn",
        "userSSN",
        "cardNumber",
        "x-auth",
        "oauth",
        "sessionid",
        "authkey",
    ] {
        assert!(policy.is_secret_key(key), "{key} is secret");
    }
    for key in [
        "email",
        "plan",
        "customer_id",
        "keyboard",
        "monkey",
        "subdomain",
        "account_id",
        "author",
        "discard",
        "classname",
        "possession",
        "lessons",
    ] {
        assert!(!policy.is_secret_key(key), "{key} isn't secret");
    }
}

#[test]
fn nested_values_record_json_pointers() {
    let policy = PayloadPolicy::default();
    let payload = shown(
        &policy,
        r#"{"account":{"id":"acct_1","api_key":"sk_test_demo_51"},"headers":[{"name":"x","value":"Bearer abcdefgh12345678"}],"a/b":{"token":"t"}}"#,
    );

    assert_eq!(payload.json["account"]["id"], "acct_1");
    assert_eq!(payload.json["account"]["api_key"], REDACTED);
    assert_eq!(
        payload.json["headers"][0]["value"],
        format!("Bearer {REDACTED}")
    );
    assert_eq!(payload.json["a/b"]["token"], REDACTED);
    // In document order: the framework keeps JSON objects' key order.
    assert_eq!(
        payload.redacted_paths,
        ["/account/api_key", "/headers/0/value", "/a~1b/token"]
    );
}

#[test]
fn credential_looking_values_are_redacted_under_any_key() {
    for (text, expected) in [
        (
            "Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.abc",
            "Authorization: Bearer [redacted]",
        ),
        (
            "charge with sk_live_51HxYz and retry",
            "charge with [redacted] and retry",
        ),
        ("card tok_visa_4242abcd", "card [redacted]"),
        (
            "jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV",
            "jwt [redacted]",
        ),
        (
            "postgres://app:hunter2@db.internal/app",
            "postgres://app:[redacted]@db.internal/app",
        ),
        ("password=hunter2 user=ada", "password=[redacted] user=ada"),
        (
            "checksum 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
            "checksum [redacted]",
        ),
        ("ghp_abcdefghijklmnopqrstuvwxyz0123456789", "[redacted]"),
        ("AKIAIOSFODNN7EXAMPLE", "[redacted]"),
        // A prefix after an underscore counts, and the words joined before it go with it.
        ("stripe_sk_live_51HxYz9 retried", "[redacted] retried"),
        ("key: billing_sk_test_abcd_old", "key: [redacted]"),
        ("legacy_ghp_abcdefghijklmnopqrstuvwxyz0123", "[redacted]"),
        ("aws_AKIAIOSFODNN7EXAMPLE", "[redacted]"),
        // A URL password with no user name, or with a raw `@` or `/` in it.
        (
            "connect redis://:R4E02pw@cache.internal:6379/0",
            "connect redis://:[redacted]@cache.internal:6379/0",
        ),
        (
            "https://bob:x@R4E03pw@api.example.com/v1",
            "https://bob:[redacted]@api.example.com/v1",
        ),
        // A hex run joined to a word by `-` or `_`, as Mailgun's keys are.
        // Assembled with `concat!` so the source holds no whole key for secret scanners to flag.
        (
            concat!("key-", "30ca3f9c2e17b4d8", "a6f0e5c9b2d1a7f3"),
            "[redacted]",
        ),
        (
            concat!("deploy_", "00da3f9c2e17b4d8", "a6f0e5c9b2d1a7f3 failed"),
            "[redacted] failed",
        ),
        // A hex run inside a path or joined by `+` is judged on its own.
        (
            "objects/9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c4b",
            "objects/[redacted]",
        ),
        (
            "http://jaeger:16686/trace/9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c4b",
            "http://jaeger:16686/trace/[redacted]",
        ),
        ("blob+9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c4b", "[redacted]"),
        // A quoted value runs to its real closing quote, past backslash escapes.
        (
            r#"{\"password\":\"V12aq\\\\V12bq\"}"#,
            r#"{\"password\":\"[redacted]\"}"#,
        ),
        (r#"password="V13aq\"V13bq""#, r#"password="[redacted]""#),
        (r"password='V14aq\'V14bq'", "password='[redacted]'"),
        // A single-quoted value ending in a backslash still closes at its last quote.
        (r"password='V15aq V15bq\'", "password='[redacted]'"),
        (
            r"secret: 'C:\V16aq\V16bq\' next=1",
            "secret: '[redacted]' next=1",
        ),
        // A pair is secret when its name would be a secret JSON key, quoted or JSON-escaped, and
        // a quoted value is hidden whole.
        (
            r#"step {\"password\":\"R4N08pw\"}"#,
            r#"step {\"password\":\"[redacted]\"}"#,
        ),
        (r#""api_key": "R4I21pw""#, r#""api_key": "[redacted]""#),
        (
            r#"password = "first R4E07second" then"#,
            r#"password = "[redacted]" then"#,
        ),
        (
            "Authorization: Token R4E10tokpw",
            "Authorization: [redacted]",
        ),
        ("Cookie: laravel_session=R4E25sess", "Cookie: [redacted]"),
        ("STRIPE_KEY=R4E29pw", "STRIPE_KEY=[redacted]"),
        ("x-api-key: R4E24pw", "x-api-key: [redacted]"),
        ("note: password=hunter2", "note: password=[redacted]"),
    ] {
        assert_eq!(redact_text(text), expected, "{text}");
    }
}

#[test]
fn ordinary_values_survive() {
    for text in [
        "ada@example.com",
        "01a234c7-65e3-7c96-8b40-f1ee6d1bd59e",
        "the provisioning API answered 503 (controlled failure 1 of 2)",
        "Basic validation failed for customer 3",
        "customers.3.approval",
        "acct_0003",
        "/var/www/app/storage/framework/cache/data",
        "build_welcome_pack_for_customer_with_long_name",
        // A provider prefix inside a word isn't a key.
        "risk_live_review",
        "task_test_runner",
        "desk_live_chat_widget",
        "stock_items_restocked",
        "send welcome email",
        "provision workspace",
        "key-value store",
        "deploy_2026_12",
        "password reset email sent",
        "https://api.example.com:8443/v1/users/42",
        // A URL password can't hold a raw `/`, so a port before a path with `@` in it stays.
        "http://localhost:5173/@vite/client",
        "https://api.example.com:443/v1/users/@me",
        concat!("deploy_", "00da3f9c2e17b4d8", "a6f0e5c9b2d1a7f"),
        "retried at 10:30:00, status: done",
    ] {
        assert_eq!(redact_text(text), text);
    }
}

#[test]
fn errors_redact_values_and_keep_the_first_line() {
    let policy = PayloadPolicy::default();
    let error = policy.error("\n  the gateway refused sk_test_abcdef123\nstack: frame 1\n");

    assert_eq!(error.first_line, "the gateway refused [redacted]");
    assert!(error.message.contains("stack: frame 1"));
    assert!(!error.message.contains("sk_test"));
    assert_eq!(first_line(&"x".repeat(400)).chars().count(), 301);
}

#[test]
fn attributes_hide_secret_names_and_redact_values() {
    let policy = PayloadPolicy::default();

    assert_eq!(policy.attribute("customer", "3"), "3");
    assert_eq!(policy.attribute("session", "abc"), REDACTED);
    assert_eq!(
        policy.attribute("note", "uses sk_live_abcdef"),
        format!("uses {REDACTED}")
    );
}

/// R2: an attribute name that looks like a credential is a secret in itself. It's replaced by
/// `[redacted N]`, numbered in name order, and its value is hidden whatever it is.
#[test]
fn credential_attribute_names_are_replaced_and_their_values_hidden() {
    let policy = PayloadPolicy::default();
    let stored: BTreeMap<String, String> = [
        ("customer", "3"),
        ("sk_live_attrname_000001", "x"),
        ("pk_test_attrname_000002", "plain"),
        ("[redacted 1]", "posing"),
        ("api_token", "plain-looking"),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .collect();

    let shown = policy.attributes(&stored);
    let expected: BTreeMap<String, String> = [
        ("customer", "3"),
        ("api_token", REDACTED),
        ("[redacted 1]", REDACTED),
        ("[redacted 2]", REDACTED),
        ("[redacted 3]", REDACTED),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .collect();
    assert_eq!(
        shown, expected,
        "every stored attribute stays, under its own name"
    );
    let text = format!("{shown:?}");
    assert!(
        !text.contains("attrname") && !text.contains("posing"),
        "{text}"
    );
    assert!(Names::replaces("sk_live_attrname_000001") && !Names::replaces("customer"));
}

/// R2: a JSON key that looks like a credential is replaced, numbered in document order across the
/// payload, its value hidden, and the reported path names the replacement, never the key.
#[test]
fn credential_json_keys_are_replaced_with_their_values() {
    let policy = PayloadPolicy::default();
    let stored = r#"{"plan":"team","sk_live_payloadkey_000001":"plain","nested":{"whsec_payloadkey_000002":{"deep":1},"ok":"yes"},"list":[{"tok_payloadkey_000003":2}]}"#;
    let payload = shown(&policy, stored);

    assert_eq!(
        payload.json,
        json!({
            "plan": "team",
            "[redacted 1]": REDACTED,
            "nested": { "[redacted 2]": REDACTED, "ok": "yes" },
            "list": [{ "[redacted 3]": REDACTED }],
        })
    );
    let mut paths = payload.redacted_paths.clone();
    paths.sort();
    assert_eq!(
        paths,
        [
            "/[redacted 1]",
            "/list/0/[redacted 3]",
            "/nested/[redacted 2]"
        ]
    );
    let text = serde_json::to_string(&payload).expect("serializes");
    assert!(!text.contains("payloadkey"), "{text}");
}

#[test]
fn hidden_mode_shows_no_payload() {
    let policy = PayloadPolicy::from_config(&config("hidden", &[], 65_536));

    assert_eq!(policy.mode, PayloadMode::Hidden);
    assert!(matches!(
        policy.payload(r#"{"plan":"team"}"#),
        Known::Redacted { .. }
    ));
    assert_eq!(policy.describe(), "hidden");
    // A value Spinto doesn't know hides too, so a typo never shows more.
    assert_eq!(
        PayloadPolicy::from_config(&config("redcated", &[], 10)).mode,
        PayloadMode::Hidden
    );
}

#[test]
fn extra_keys_come_from_the_config() {
    let policy = PayloadPolicy::from_config(&config("redacted", &["Tax_ID", " "], 65_536));

    assert_eq!(policy.extra_keys, ["tax_id"]);
    let payload = shown(
        &policy,
        r#"{"tax_id":"12-345","customer_tax_id":"9","plan":"team"}"#,
    );
    assert_eq!(
        payload.json,
        json!({"tax_id": REDACTED, "customer_tax_id": REDACTED, "plan": "team"})
    );
}

#[test]
fn large_payloads_are_cut_after_redaction() {
    let policy = PayloadPolicy::from_config(&config("redacted", &[], 40));
    let stored = r#"{"password":"hunter2","notes":"ééééééééééééééééééééééééééé"}"#;
    let payload = shown(&policy, stored);

    assert!(payload.truncated);
    let text = payload.json.as_str().expect("a cut payload is text");
    assert!(text.len() <= 40);
    assert!(text.starts_with(r#"{"notes":"#) || text.starts_with(r#"{"password":"[redacted]""#));
    assert!(!text.contains("hunter2"));
    assert_eq!(payload.redacted_paths, ["/password"]);
    assert_eq!(payload.bytes, stored.len());
}

#[test]
fn text_that_isnt_json_is_unknown() {
    assert!(matches!(
        PayloadPolicy::default().payload("not json"),
        Known::Unknown { .. }
    ));
}

/// Redaction takes time in proportion to the text, even text built to make a pattern rescan:
/// every input here once took minutes.
#[test]
fn adversarial_text_is_redacted_in_proportional_time() {
    for unit in ["k=", "a://b:", "password=", "\"\\"] {
        let text = unit.repeat(100_000 / unit.len());
        let started = std::time::Instant::now();
        redact_text(&text);
        let took = started.elapsed();
        assert!(
            took < std::time::Duration::from_secs(2),
            "{unit:?}: {took:?}"
        );
    }
}
