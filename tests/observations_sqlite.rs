//! Spinto's tables on SQLite: its migrations, idempotent writes, the prune command, the reader's
//! job history and workers, and what happens when the tables are missing.

use std::path::PathBuf;

use laravel::Application;
use laravel::config::database::ConnectionConfig;
use laravel::db::{self, values};
use laravel::testing::MakesConsoleRequests;
use laravel::time::Timestamp;
use spinto::contracts::observations::WorkerLiveness;
use spinto::observations::rows::ObservationRow;
use spinto::observations::{Unreadable, flush, pending, record};
use spinto::workflows::Reader;

struct Database(PathBuf);

impl Database {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "spinto-observations-{name}-{}.sqlite",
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

fn app(database: &Database) -> Application {
    let url = format!("sqlite://{}?mode=rwc", database.0.display());
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(move |config, _| {
            config.database.default = "primary".into();
            config
                .database
                .connections
                .insert("primary".into(), ConnectionConfig::new(url));
        })
        .with_providers(|providers| {
            providers.add(spinto::Spinto::new());
        })
        .create()
}

fn ago(now: Timestamp, seconds: i64) -> Timestamp {
    Timestamp::from_second(now.as_second() - seconds).unwrap()
}

fn observation(kind: &str, subject: &str, at: Timestamp) -> ObservationRow {
    ObservationRow {
        kind: kind.into(),
        subject: subject.into(),
        part: String::new(),
        attempt: 1,
        at,
        job: None,
        job_attempt: None,
        name: "laravel.workflow.advance.v1".into(),
        outcome: Some("succeeded".into()),
        duration_ms: Some(840),
        error_line: None,
        queue: Some("default".into()),
        trace_id: None,
    }
}

#[laravel::test]
async fn observations_are_written_once_read_back_and_pruned() {
    // One test, because the observation buffer is one per process.
    let database = Database::new("tables");
    let app = app(&database);

    // Before `migrate` the tables are missing: writing drops the batch, and reading refuses.
    let (written, left, workers) = app
        .scope(async || {
            let now = laravel::now().timestamp();
            record(observation("job-attempt", "database:1", now));
            let written = flush().await;
            let left = pending().0;
            (written, left, Reader::new().workers().await)
        })
        .await;
    assert_eq!(written, 0);
    assert_eq!(left, 0, "the failed batch is dropped, not kept");
    let error = workers.unwrap_err();
    assert!(error.is::<Unreadable>(), "{error}");

    app.command("migrate").await.assert_exit_code(0);

    let now = app.scope(async || laravel::now().timestamp()).await;
    let run = "019ae0b2-5c41-7d3a-9e11-3f7c2a8b6d10";
    let mut advance = observation("advance", run, ago(now, 60));
    advance.job = Some("database:7".into());
    advance.job_attempt = Some(1);
    advance.attempt = 0;
    advance.name = "customers.onboard".into();
    let rows = [
        observation("job-attempt", "database:7", ago(now, 59)),
        advance,
        observation("job-attempt", "database:8", ago(now, 10 * 86_400)),
    ];

    let (first, second, count) = app
        .scope(async || {
            rows.iter().cloned().for_each(record);
            let first = flush().await;
            rows.iter().cloned().for_each(record);
            let second = flush().await;
            let count = db::table("spinto_observations").count().await.unwrap();
            (first, second, count)
        })
        .await;
    assert_eq!((first, second, count), (3, 3, 3));

    let history = app
        .scope(async || Reader::new().job("database:7").await)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(history.attempts.len(), 1);
    assert_eq!(history.attempts[0].runs, [run]);
    assert_eq!(history.runs[0].run_id, run);

    app.command("spinto:prune").await.assert_exit_code(0);
    let left: Vec<String> = app
        .scope(async || {
            db::table("spinto_observations")
                .order_by("subject")
                .pluck("subject")
                .await
        })
        .await
        .unwrap();
    assert_eq!(left, [run, "database:7"]);

    let workers = app
        .scope(async || {
            db::table("spinto_worker_sightings")
                .insert([
                    values! {
                        host: "web-1", pid: 11_i64, started_at: ago(now, 600),
                        connection: "database", queues: r#"["default"]"#, last_seen_at: ago(now, 5),
                    },
                    values! {
                        host: "web-1", pid: 12_i64, started_at: ago(now, 600),
                        connection: "database", queues: r#"["default"]"#, last_seen_at: ago(now, 61),
                    },
                ])
                .await
                .unwrap();
            Reader::at(now).workers().await
        })
        .await
        .unwrap();
    let liveness: Vec<_> = workers
        .workers
        .iter()
        .map(|worker| (worker.pid, worker.liveness))
        .collect();
    assert_eq!(
        liveness,
        [(11, WorkerLiveness::Seen), (12, WorkerLiveness::NotSeen)]
    );
}
