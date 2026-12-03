//! Tables that aren't the ones this version reads, as after a rollback, a missed migration or a new
//! runtime (SPEC R50). Spinto says what's missing, on every surface, and nothing turns into an empty
//! answer.

use std::path::PathBuf;

use laravel::Application;
use laravel::config::database::ConnectionConfig;
use laravel::db::{self, schema::Blueprint};
use laravel::http::Request;
use laravel::testing::prelude::*;
use spinto::Spinto;
use spinto::contracts::{CheckOutcome, Known};
use spinto::queues::Queues;
use spinto::workflows::Reader;

mod workflow_schema {
    laravel::workflow::tables!();
}

mod queue_schema {
    laravel::queue::tables!();
}

const TOKEN: &str = "drift-test-token-0123456789abcdef-0123456789";

struct Anyone;

impl spinto::Authorize for Anyone {
    async fn authorize(&self, _: &Request) -> laravel::Result<bool> {
        Ok(true)
    }
}

/// A SQLite database file that's deleted when the test ends.
struct Database(PathBuf);

impl Drop for Database {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A migrated host, after `drift` changed one of its tables.
async fn host(
    name: &str,
    table: &str,
    drift: impl FnOnce(&mut Blueprint),
) -> (Database, Application) {
    let path =
        std::env::temp_dir().join(format!("spinto-drift-{name}-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let url = format!("sqlite://{}?mode=rwc", path.display());
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "database"),
            ("WORKFLOW_STORE", "database"),
            ("SPINTO_MCP_TOKEN", TOKEN),
        ])
        .with_config(move |config, _| {
            config.database.default = "primary".into();
            config
                .database
                .connections
                .insert("primary".into(), ConnectionConfig::new(url));
        })
        .with_providers(|providers| {
            providers.add(Spinto::new().authorize(Anyone));
        })
        .create();

    app.command("migrate").await.assert_exit_code(0);
    app.scope(async || {
        let connection = db::default_connection()?;
        connection.transaction(workflow_schema::migrate).await?;
        connection.transaction(queue_schema::migrate).await?;
        connection.schema().alter(table, drift).await
    })
    .await
    .unwrap();

    (Database(path), app)
}

#[laravel::test]
async fn a_renamed_column_of_the_runtimes_is_named_and_never_reads_as_no_runs() {
    let (_database, app) = host("runtime", "workflow_runs", |table| {
        table.rename_column("wake_at", "wakes_at");
    })
    .await;

    let schema = app
        .scope(async || Reader::new().capabilities().await)
        .await
        .unwrap()
        .schema;
    assert_eq!(schema.outcome, CheckOutcome::Fail);
    assert_eq!(schema.missing, ["workflow_runs.wake_at"]);

    for (path, component, prop) in [
        ("/spinto", "Overview", "overview"),
        ("/spinto/runs", "Runs/Index", "rows"),
        ("/spinto/environment", "Environment", "capabilities"),
    ] {
        let read = read(&app, path, component, prop).await;
        assert!(
            read.contains("workflow_runs.wake_at"),
            "{path} names the missing column: {read}"
        );
    }
}

/// What a page asks for once it's open.
async fn read(app: &Application, path: &str, component: &str, prop: &str) -> String {
    let page = app.get(path).await;
    page.assert_ok();
    let html = page.text();
    let version = html
        .split_once(r#""version":""#)
        .and_then(|(_, rest)| rest.split_once('"'))
        .expect("a version")
        .0;
    let read = app
        .get(path)
        .header("x-inertia", "true")
        .header("x-inertia-version", version)
        .header("x-inertia-partial-component", component)
        .header("x-inertia-partial-data", prop)
        .await;
    read.assert_ok();

    read.text()
}

#[laravel::test]
async fn a_missing_column_of_spintos_own_is_named_and_not_called_present() {
    let (_database, app) = host("own", "spinto_observations", |table| {
        table.drop_column("trace_id");
    })
    .await;

    let history = app
        .scope(async || Queues::new().capabilities().await)
        .await
        .job_history;

    match history {
        Known::Unsupported { reason } => {
            assert!(reason.contains("spinto_observations.trace_id"), "{reason}");
            assert!(reason.contains("migrate"), "{reason}");
        }
        other => panic!("a table without one of its columns reads as {other:?}"),
    }
    let traces = read(&app, "/spinto/traces", "Traces", "rows").await;
    assert!(
        traces.contains("Spinto couldn't read"),
        "the traces page says so: {traces}"
    );
}

#[laravel::test]
async fn worker_check_ins_that_cant_be_read_arent_no_workers() {
    let (_database, app) = host("sightings", "spinto_worker_sightings", |table| {
        table.drop_column("queues");
    })
    .await;

    let workers = read(&app, "/spinto/workers", "Workers", "rows").await;
    assert!(
        workers.contains("Spinto couldn't read"),
        "the workers page says so: {workers}"
    );

    // Job history doesn't need that table, and the schema check names what it lacks.
    let history = app
        .scope(async || Queues::new().capabilities().await)
        .await
        .job_history;
    let Known::Value { value } = history else {
        panic!("{history:?}");
    };
    assert_eq!(value.schema.outcome, CheckOutcome::Fail);
    assert_eq!(value.schema.missing, ["spinto_worker_sightings.queues"]);
    let environment = read(&app, "/spinto/environment", "Environment", "capabilities").await;
    assert!(
        environment.contains("spinto_worker_sightings.queues"),
        "the environment names it: {environment}"
    );

    // An agent that reads only the text is told too.
    let agent = app
        .post("/spinto/mcp")
        .header("host", "localhost")
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .body(r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_runtime_capabilities","arguments":{}}}"#)
        .await;
    agent.assert_ok();
    let text = agent.json()["result"]["content"][0]["text"].clone();
    assert!(
        text.as_str()
            .unwrap()
            .contains("Missing: spinto_worker_sightings.queues."),
        "its text names it: {text}"
    );
}
