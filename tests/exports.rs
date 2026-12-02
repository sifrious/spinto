//! Report exports show no more than their pages (SPEC R80, R81, C13): the same gate, the same
//! redaction, no hidden context, and payloads only when the export includes them and
//! `SPINTO_PAYLOADS` allows them.

use std::path::PathBuf;

use laravel::Application;
use laravel::config::database::ConnectionConfig;
use laravel::db::{self, values};
use laravel::http::Request;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use spinto::{Authorize, Spinto};

mod workflow_schema {
    laravel::workflow::tables!();
}

mod queue_schema {
    laravel::queue::tables!();
}

const RUN: &str = "019ae0b2-5c41-7d3a-9e11-3f7c2a8b6d10";
const ACCESS_HEADER: &str = "x-test-access";

/// Values that must never leave Spinto: credentials the redaction replaces, an attribute name and
/// a JSON key that look like credentials, and a hidden context value and its name, which the
/// reader drops.
const SECRETS: [&str; 8] = [
    "tok_live_fixture_secret_42",
    "sk_live_fixture_attrname_7",
    "sk_live_fixture_payloadkey_9",
    "sk_live_fixture_secret_99",
    "hunter2-fixture",
    "pin-fixture-hidden-7",
    "support_pin",
    "hidden_context",
];

struct AllowWithHeader;

impl Authorize for AllowWithHeader {
    async fn authorize(&self, request: &Request) -> laravel::Result<bool> {
        Ok(request.header(ACCESS_HEADER) == Some("allow"))
    }
}

/// A SQLite database file that's deleted when the test ends.
struct Database(PathBuf);

impl Database {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "spinto-exports-{name}-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        Self(path)
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn ago(now: Timestamp, seconds: i64) -> Timestamp {
    Timestamp::from_second(now.as_second() - seconds).unwrap()
}

/// A host with one finished run and one failed job, each carrying credentials and hidden context.
async fn host(database: &Database, payloads: &str) -> Application {
    let url = format!("sqlite://{}?mode=rwc", database.0.display());
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "false"),
            ("APP_NAME", "Exports test"),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "database"),
            ("WORKFLOW_STORE", "database"),
            ("OTEL_SDK_DISABLED", "true"),
            ("INERTIA_SSR", "false"),
            ("SPINTO_PAYLOADS", payloads),
        ])
        .with_config(move |config, _| {
            config.database.default = "primary".into();
            config
                .database
                .connections
                .insert("primary".into(), ConnectionConfig::new(url));
        })
        .with_providers(|providers| {
            providers.add(Spinto::new().authorize(AllowWithHeader));
        })
        .create();

    app.command("migrate").await.assert_exit_code(0);
    app.scope(async || {
        let connection = db::default_connection()?;
        connection.transaction(workflow_schema::migrate).await?;
        connection.transaction(queue_schema::migrate).await?;

        let now = laravel::now().timestamp();
        db::table("workflow_runs")
            .insert(values! {
                id: RUN,
                workflow: "tests.sign-up",
                input: r#"{"email":"ada@example.com","billing_token":"tok_live_fixture_secret_42","sk_live_fixture_payloadkey_9":"plain"}"#,
                context: r#"{"logged":{"tenant":"acme"},"hidden":{"support_pin":"pin-fixture-hidden-7"}}"#,
                connection: "database",
                queue: "default",
                status: "completed",
                output: r#"{"account":"acct_7","api_key":"sk_live_fixture_secret_99"}"#,
                created_at: ago(now, 120),
                finished_at: ago(now, 60),
            })
            .await?;
        db::table("workflow_attributes")
            .insert(values! {
                run_id: RUN,
                name: "api_token",
                value: "tok_live_fixture_secret_42",
            })
            .await?;
        db::table("workflow_attributes")
            .insert(values! {
                run_id: RUN,
                name: "sk_live_fixture_attrname_7",
                value: "x",
            })
            .await?;
        db::table("workflow_steps")
            .insert(values! {
                run_id: RUN,
                kind: "step",
                name: "create account",
                status: "completed",
                tries: 1_i64,
                output: r#"{"login":"ada","password":"hunter2-fixture"}"#,
                started_at: ago(now, 110),
                finished_at: ago(now, 100),
            })
            .await?;
        let payload = json!({
            "job": "tests.charge",
            "display_name": "tests.charge",
            "data": { "customer": 7, "card_token": "tok_live_fixture_secret_42" },
            "context": { "tenant": "acme" },
            "hidden_context": { "support_pin": "pin-fixture-hidden-7" },
        });
        db::table("failed_jobs")
            .insert(values! {
                job_id: "4f2d8c1e-9a7b-4c3d-8e5f-6a1b2c3d4e5f",
                connection: "database",
                queue: "default",
                payload: payload.to_string(),
                error: "The card was declined for key sk_live_fixture_secret_99",
                failed_at: ago(now, 30),
            })
            .await?;

        Ok::<(), laravel::Error>(())
    })
    .await
    .unwrap();

    app
}

fn assert_no_secrets(surface: &str, body: &str) {
    for secret in SECRETS {
        assert!(!body.contains(secret), "{surface} shows {secret:?}: {body}");
    }
}

async fn export(app: &Application, url: &str) -> Value {
    let response = app.get(url).header(ACCESS_HEADER, "allow").await;
    response.assert_ok();

    let disposition = response.header("content-disposition").unwrap_or_default();
    assert!(
        disposition.starts_with("attachment;") && disposition.contains("spinto-"),
        "{url} downloads as a file: {disposition}"
    );
    assert!(
        response
            .header("content-type")
            .unwrap_or_default()
            .starts_with("application/json"),
        "{url} is JSON"
    );
    assert_no_secrets(url, &response.text());

    response.json()
}

fn keys(sections: &Value) -> Vec<&str> {
    sections
        .as_array()
        .unwrap()
        .iter()
        .map(|section| section["key"].as_str().unwrap())
        .collect()
}

#[laravel::test]
async fn a_guest_gets_no_export_in_either_format() {
    let database = Database::new("guest");
    let app = host(&database, "redacted").await;

    for url in [
        format!("/spinto/reports/run/{RUN}?format=json&sections=payloads"),
        format!("/spinto/reports/run/{RUN}"),
        "/spinto/reports/runs?format=json".to_owned(),
        "/spinto/reports/failures".to_owned(),
        "/spinto/reports/queues?format=json&sections=failedJobs,payloads".to_owned(),
        "/spinto/reports/environment?format=json".to_owned(),
    ] {
        let refused = app.get(&url).await;
        refused
            .assert_forbidden()
            .assert_dont_see("spinto.v1")
            .assert_dont_see("data-page");
        assert_eq!(refused.header("content-disposition"), None, "{url}");
        assert_no_secrets(&url, &refused.text());

        app.get(&url)
            .header(ACCESS_HEADER, "deny")
            .header("accept", "application/json")
            .await
            .assert_forbidden()
            .assert_dont_see("spinto.v1");
    }
}

#[laravel::test]
async fn a_run_export_is_redacted_and_leaves_payloads_out_unless_asked() {
    let database = Database::new("run");
    let app = host(&database, "redacted").await;

    let report = export(&app, &format!("/spinto/reports/run/{RUN}?format=json")).await;
    assert_eq!(report["contractVersion"], "spinto.v1");
    assert_eq!(report["kind"], "run");
    assert_eq!(report["application"], "Exports test");
    assert_eq!(report["payloads"], "redacted");
    assert_eq!(
        keys(&report["sections"]),
        [
            "graph", "timeline", "entries", "attempts", "waits", "checks"
        ]
    );
    assert_eq!(keys(&report["omitted"]), ["payloads"]);
    let records = &report["records"];
    assert_eq!(records["run"]["id"], RUN);
    assert_eq!(
        records["contextKeys"],
        json!({ "state": "value", "value": ["tenant"] })
    );
    assert!(records.get("input").is_none(), "{records}");
    assert!(records.get("output").is_none(), "{records}");
    assert_eq!(records["entries"][0]["output"]["state"], "redacted");
    assert_eq!(
        records["entries"][0]["output"]["reason"],
        spinto::exports::LEFT_OUT
    );
    assert!(
        report["provenance"]
            .as_array()
            .unwrap()
            .iter()
            .all(|source| source["key"].is_null()),
        "{}",
        report["provenance"]
    );

    let report = export(
        &app,
        &format!("/spinto/reports/run/{RUN}?format=json&sections=entries,payloads"),
    )
    .await;
    assert_eq!(keys(&report["sections"]), ["entries", "payloads"]);
    let records = &report["records"];
    assert_eq!(
        records["input"]["value"]["json"]["billing_token"],
        "[redacted]"
    );
    assert_eq!(
        records["input"]["value"]["json"]["email"],
        "ada@example.com"
    );
    assert_eq!(records["output"]["value"]["json"]["api_key"], "[redacted]");
    assert_eq!(
        records["entries"][0]["output"]["value"]["json"]["password"],
        "[redacted]"
    );
    assert!(records.get("graph").is_none());

    // The printable page carries the same report.
    let page = app
        .get(format!(
            "/spinto/reports/run/{RUN}?sections=entries,payloads"
        ))
        .header(ACCESS_HEADER, "allow")
        .await;
    page.assert_ok()
        .assert_inertia()
        .component("Reports/Run")
        .equals("report.kind", "run")
        .equals(
            "report.records.input.value.json.billing_token",
            "[redacted]",
        );
    assert_no_secrets("the printable run report", &page.text());
}

#[laravel::test]
async fn a_credential_attribute_exports_as_redacted() {
    let database = Database::new("attribute");
    let app = host(&database, "redacted").await;

    // The exports reuse the pages' readers, so an attribute named like a credential reads
    // `[redacted]` in the run's export and in the runs list's, and its value never leaves.
    let report = export(&app, &format!("/spinto/reports/run/{RUN}?format=json")).await;
    assert_eq!(
        report["records"]["run"]["attributes"]["api_token"], "[redacted]",
        "{}",
        report["records"]["run"]
    );

    let report = export(&app, "/spinto/reports/runs?format=json&sections=runs").await;
    assert_eq!(
        report["records"]["runs"]["items"][0]["attributes"]["api_token"], "[redacted]",
        "{}",
        report["records"]["runs"]
    );
}

/// A run waiting for a token named like a credential (C10). The run's export and the waiting
/// runs' show the token as `[redacted N]`, as the pages do, and the token never leaves.
#[laravel::test]
async fn a_credential_wait_name_exports_as_redacted() {
    let database = Database::new("wait-name");
    let app = host(&database, "redacted").await;
    let waiting = "019ae0b2-5c41-7d3a-9e11-3f7c2a8b6d11";
    let token = "sk_live_fixture_wait_77";
    app.scope(async || {
        let now = laravel::now().timestamp();
        db::table("workflow_runs")
            .insert(values! {
                id: waiting,
                workflow: "tests.sign-up",
                input: "{}",
                context: "{}",
                connection: "database",
                queue: "default",
                status: "waiting",
                created_at: ago(now, 50),
            })
            .await?;
        db::table("workflow_steps")
            .insert(values! {
                run_id: waiting,
                kind: "wait",
                name: token,
                status: "pending",
                tries: 0_i64,
                started_at: ago(now, 40),
            })
            .await?;
        db::table("workflow_waits")
            .insert(values! { run_id: waiting, token: token, number: 1_i64 })
            .await?;

        Ok::<(), laravel::Error>(())
    })
    .await
    .unwrap();

    let report = export(&app, &format!("/spinto/reports/run/{waiting}?format=json")).await;
    assert_eq!(
        report["records"]["run"]["waitingFor"],
        json!(["[redacted 1]"])
    );
    let page = app
        .get(format!("/spinto/reports/run/{waiting}"))
        .header(ACCESS_HEADER, "allow")
        .await;
    page.assert_ok();
    let report = export(&app, "/spinto/reports/waiting?format=json&sections=runs").await;
    assert_eq!(report["records"]["runs"]["items"][0]["id"], waiting);
    for body in [page.text(), report.to_string()] {
        assert!(
            !body.contains(token),
            "an export shows the wait token: {body}"
        );
        assert!(body.contains("[redacted 1]"), "{body}");
    }

    // The runs export filters through the page's read, so a guess at the fixture's redacted
    // `api_token` value finds nothing there either (R2).
    for guess in [
        "search=tok_live_fixture_sec",
        "attribute=api_token=tok_live_fixture_sec",
    ] {
        let report = export(
            &app,
            &format!("/spinto/reports/runs?format=json&sections=runs&{guess}"),
        )
        .await;
        assert_eq!(report["records"]["runs"]["items"], json!([]), "{guess}");
        assert_eq!(
            report["records"]["runs"]["total"],
            json!({ "state": "value", "value": 0 }),
            "{guess}"
        );
    }
    let report = export(
        &app,
        "/spinto/reports/runs?format=json&sections=runs&search=fixture_wait",
    )
    .await;
    assert_eq!(
        report["records"]["runs"]["items"],
        json!([]),
        "a wait token isn't searchable"
    );
}

#[laravel::test]
async fn a_queues_export_drops_hidden_context_and_payloads_unless_asked() {
    let database = Database::new("queues");
    let app = host(&database, "redacted").await;

    let report = export(&app, "/spinto/reports/queues?format=json").await;
    assert_eq!(
        keys(&report["sections"]),
        ["queues", "failedJobs", "batches"]
    );
    let job = &report["records"]["failedJobs"]["page"]["value"]["items"][0];
    assert_eq!(job["name"]["value"], "tests.charge");
    assert_eq!(job["payload"]["state"], "redacted");
    assert_eq!(job["contextKeys"]["value"], json!(["tenant"]));

    let report = export(
        &app,
        "/spinto/reports/queues?format=json&sections=failedJobs,payloads&connection=database&rows=5",
    )
    .await;
    assert_eq!(keys(&report["sections"]), ["failedJobs", "payloads"]);
    let job = &report["records"]["failedJobs"]["page"]["value"]["items"][0];
    let shown = &job["payload"]["value"]["json"];
    assert_eq!(shown["data"]["card_token"], "[redacted]");
    assert_eq!(shown["data"]["customer"], 7);
    assert!(shown.get("hidden_context").is_none(), "{shown}");
    assert!(shown.get("context").is_none(), "{shown}");
    let filters: Vec<(&str, &str)> = report["filters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|filter| {
            (
                filter["key"].as_str().unwrap(),
                filter["value"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(filters, [("connection", "database"), ("rows", "5")]);
}

#[laravel::test]
async fn hidden_payloads_stay_out_of_every_export_whatever_it_asks() {
    let database = Database::new("hidden");
    let app = host(&database, "hidden").await;

    let report = export(
        &app,
        &format!("/spinto/reports/run/{RUN}?format=json&sections=entries,payloads"),
    )
    .await;
    assert_eq!(report["payloads"], "hidden");
    assert_eq!(keys(&report["sections"]), ["entries"]);
    let omitted = report["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .find(|section| section["key"] == "payloads")
        .unwrap();
    assert!(
        omitted["reason"]
            .as_str()
            .unwrap()
            .starts_with("SPINTO_PAYLOADS=hidden"),
        "{omitted}"
    );
    assert!(report["records"].get("input").is_none());
    assert_eq!(
        report["records"]["entries"][0]["output"]["state"],
        "redacted"
    );

    let report = export(
        &app,
        "/spinto/reports/queues?format=json&sections=failedJobs,payloads",
    )
    .await;
    assert_eq!(keys(&report["sections"]), ["failedJobs"]);
    assert_eq!(
        report["records"]["failedJobs"]["page"]["value"]["items"][0]["payload"]["state"],
        "redacted"
    );
}

#[laravel::test]
async fn list_and_environment_exports_carry_their_filters_and_counts() {
    let database = Database::new("lists");
    let app = host(&database, "redacted").await;

    let report = export(
        &app,
        "/spinto/reports/runs?format=json&status=completed&range=7d&rows=10",
    )
    .await;
    assert_eq!(report["title"], "Runs");
    assert_eq!(report["records"]["runs"]["items"][0]["id"], RUN);
    assert_eq!(report["records"]["runs"]["perPage"], 10);
    assert_eq!(report["records"]["summary"]["runs"], 1);
    assert_eq!(report["records"]["summary"]["byStatus"]["completed"], 1);
    let filters: Vec<(&str, &str)> = report["filters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|filter| {
            (
                filter["key"].as_str().unwrap(),
                filter["text"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        filters,
        [
            ("status", "completed"),
            ("range", "Last 7 days"),
            ("rows", "The newest 10 runs, at most")
        ]
    );

    let report = export(&app, "/spinto/reports/failures?format=json&sections=runs").await;
    assert_eq!(report["records"]["runs"]["items"], json!([]));
    assert_eq!(keys(&report["omitted"]), ["summary"]);

    let report = export(&app, "/spinto/reports/environment?format=json").await;
    assert_eq!(report["records"]["capabilities"]["payloads"], "redacted");
    assert_eq!(report["provenance"][0]["source"], "derived");

    for missing in [
        "/spinto/reports/workers".to_owned(),
        "/spinto/reports/run/019ae0b2-0000-7000-8000-000000000000?format=json".to_owned(),
        "/spinto/reports/run/not-a-run".to_owned(),
    ] {
        app.get(&missing)
            .header(ACCESS_HEADER, "allow")
            .await
            .assert_not_found();
    }
}
