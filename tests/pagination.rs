//! Paging loses nothing and repeats nothing: the pages of a list, put together, are the list.
//!
//! The job history is the hard case, because its order starts with a time and many attempts can end
//! at the same one. The rows here are written through the observer's own `record` and `flush`, with
//! tied times across several connections, jobs that ran the same attempt number twice (`queue:retry`
//! starts a job's count again), and times one microsecond apart. Runs, failed jobs and batches page
//! by a primary key, and are checked the same way.
//!
//! SQLite needs nothing. PostgreSQL needs a database the test may wipe:
//!
//! ```shell
//! SPINTO_PAGINATION_DATABASE_URL=postgres://127.0.0.1/spinto_pagination \
//!     cargo test --test pagination -- --ignored --nocapture
//! ```

use laravel::Application;
use laravel::config::database::ConnectionConfig;
use laravel::db::{self, col, values};
use laravel::testing::MakesConsoleRequests;
use laravel::time::Timestamp;
use spinto::contracts::RunFilters;
use spinto::contracts::observations::JobAttempt;
use spinto::contracts::queues::{BatchFilters, FailedJobFilters};
use spinto::observations::rows::ObservationRow;
use spinto::observations::{JobFilters, flush, record};
use spinto::queues::Queues;
use spinto::workflows::{Reader, ReaderError};

mod workflow_tables {
    laravel::workflow::tables!();
}

mod queue_tables {
    laravel::queue::tables!();
}

/// The most a page holds.
const MAX: u32 = 100;

/// One attempt, as the list identifies it.
type Key = (Timestamp, String, i64);

fn app(url: String) -> Application {
    app_at(url, None)
}

/// The application, with its connection's `time_precision` when one is given.
fn app_at(url: String, time_precision: Option<u8>) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("WORKFLOW_STORE", "database")
        .with_config(move |config, _| {
            config.database.default = "primary".into();
            let mut connection = ConnectionConfig::new(url);
            if let Some(precision) = time_precision {
                connection.time_precision = precision;
            }
            config
                .database
                .connections
                .insert("primary".into(), connection);
        })
        .with_providers(|providers| {
            providers.add(spinto::Spinto::new());
        })
        .create()
}

fn attempt(job: &str, attempt: i64, at: Timestamp, outcome: &str) -> ObservationRow {
    ObservationRow {
        kind: "job-attempt".into(),
        subject: job.into(),
        part: String::new(),
        attempt,
        at,
        job: None,
        job_attempt: None,
        name: if job.ends_with('7') {
            "send.invoice"
        } else {
            "laravel.workflow.advance.v1"
        }
        .into(),
        outcome: Some(outcome.into()),
        duration_ms: Some(12),
        error_line: None,
        queue: Some(if attempt == 1 { "default" } else { "slow" }.into()),
        trace_id: None,
    }
}

/// 340 attempts ending at `now` or just before it: 240 at one time, on three connections whose
/// names sort differently by byte and by language, 60 at another, then pairs a microsecond apart,
/// and jobs that ran attempt 1 twice.
fn attempts(now: Timestamp) -> Vec<ObservationRow> {
    let micros = |back: i64| Timestamp::from_microsecond(now.as_microsecond() - back).unwrap();
    let tied = micros(1_000_000);
    let mut rows = Vec::new();
    for connection in ["database", "Database-eu", "redis"] {
        for job in 0..40 {
            for number in 1..=2 {
                let outcome = if number == 1 { "retrying" } else { "succeeded" };
                rows.push(attempt(
                    &format!("{connection}:{job}"),
                    number,
                    tied,
                    outcome,
                ));
            }
        }
    }
    for job in 100..160 {
        rows.push(attempt(
            &format!("database:{job}"),
            1,
            micros(2_000_000),
            "succeeded",
        ));
    }
    for job in 200..220 {
        rows.push(attempt(
            &format!("redis:{job}"),
            1,
            micros(3_000_000 + job % 2),
            "succeeded",
        ));
    }
    for job in 300..310 {
        for back in [5_000_000, 4_000_000] {
            rows.push(attempt(&format!("redis:{job}"), 1, micros(back), "failed"));
        }
    }
    rows
}

/// Every attempt that matches, in the list's order, read in one query.
async fn truth(name: Option<&str>, queue: Option<&str>, outcome: Option<&str>) -> Vec<Key> {
    let rows: Vec<(Timestamp, String, i64)> = db::table("spinto_observations")
        .filter(col("kind").eq("job-attempt"))
        .when_some(name, |q, name| q.filter(col("name").eq(name)))
        .when_some(queue, |q, queue| q.filter(col("queue").eq(queue)))
        .when_some(outcome, |q, outcome| q.filter(col("outcome").eq(outcome)))
        .select(["at", "subject", "attempt"])
        .order_by(col("at").desc())
        .order_by(col("subject").desc())
        .order_by(col("attempt").desc())
        .get()
        .await
        .unwrap();
    rows
}

fn key(item: &JobAttempt) -> Key {
    (
        *item.finished_at.as_value().expect("a settled attempt"),
        item.job.clone(),
        i64::from(item.attempt),
    )
}

/// Every page's attempts, one after another.
async fn pages(reader: &Reader, filters: &JobFilters) -> Vec<Key> {
    let mut seen = Vec::new();
    let mut filters = filters.clone();
    loop {
        let page = reader.job_attempts(&filters).await.unwrap();
        assert!(page.items.len() <= page.per_page as usize);
        seen.extend(page.items.iter().map(key));
        assert!(seen.len() <= 1_000, "paging doesn't end");
        let Some(cursor) = page.next_cursor else {
            return seen;
        };
        filters.cursor = Some(cursor);
    }
}

async fn every_page_together_is_the_list(app: &Application) {
    app.command("migrate:fresh").await.assert_exit_code(0);
    app.scope(async || {
        let now = laravel::now().timestamp();
        attempts(now).into_iter().for_each(record);
        assert_eq!(flush().await, 340);
        let reader = Reader::at(now);

        let mut wrong = Vec::new();
        for (name, queue, outcome, range) in [
            (None, None, None, None),
            (None, None, None, Some("1h")),
            (Some("send.invoice"), None, None, None),
            (None, Some("slow"), None, Some("24h")),
            (Some("send.invoice"), Some("default"), Some("retrying"), None),
            (None, None, Some("failed"), None),
        ] {
            let expected = truth(name, queue, outcome).await;
            assert!(!expected.is_empty());
            for per_page in 1..=MAX {
                let filters = JobFilters {
                    name: name.map(str::to_owned),
                    queue: queue.map(str::to_owned),
                    outcome: outcome.map(str::to_owned),
                    range: range.map(str::to_owned),
                    cursor: None,
                    per_page: Some(per_page),
                };
                let seen = pages(&reader, &filters).await;
                if seen != expected {
                    wrong.push(format!(
                        "{per_page} per page, name {name:?}, queue {queue:?}, outcome {outcome:?}, range {range:?}: {} of {}",
                        seen.len(),
                        expected.len()
                    ));
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "{} of 600 page sizes and filters lost, repeated or reordered attempts:\n{}",
            wrong.len(),
            wrong.join("\n")
        );
    })
    .await;
}

/// What the observer writes and the prune deletes while someone pages (docs/observations.md says
/// the same in words).
async fn writes_between_pages_repeat_nothing_and_drop_nothing(app: &Application) {
    app.command("migrate:fresh").await.assert_exit_code(0);
    app.scope(async || {
        let now = laravel::now().timestamp();
        let at = |seconds: i64| Timestamp::from_second(now.as_second() - seconds).unwrap();
        for job in 10..20 {
            record(attempt(&format!("database:{job}"), 1, at(60), "succeeded"));
        }
        flush().await;
        let reader = Reader::at(now);
        let mut filters = JobFilters {
            per_page: Some(5),
            ..JobFilters::default()
        };
        let first = reader.job_attempts(&filters).await.unwrap();

        // Newer than the first page, tied with its last row on both sides of it, and older.
        record(attempt("database:99", 1, at(1), "succeeded"));
        record(attempt("database:99", 1, at(60), "succeeded"));
        record(attempt("database:01", 1, at(60), "succeeded"));
        record(attempt("database:02", 1, at(61), "succeeded"));
        flush().await;
        // Pruned while its page is still to come.
        db::table("spinto_observations")
            .filter(col("subject").eq("database:10"))
            .delete()
            .await
            .unwrap();

        filters.cursor = first.next_cursor.clone();
        let mut jobs: Vec<String> = first.items.iter().map(|item| item.job.clone()).collect();
        jobs.extend(
            pages(&reader, &filters)
                .await
                .into_iter()
                .map(|(_, job, _)| job),
        );
        assert_eq!(
            jobs,
            [
                "19", "18", "17", "16", "15", "14", "13", "12", "11", "01", "02"
            ]
            .map(|job| format!("database:{job}"))
        );
    })
    .await;
}

/// A connection whose `time_precision` was lowered after the attempts were written can't send their
/// times back, so the list stops and says why. It used to go on and lose attempts.
async fn a_coarser_connection_says_it_cant_go_on(url: String, cursor: String) {
    let app = app_at(url, Some(0));
    app.scope(async || {
        let reader = Reader::new();
        let filters = JobFilters {
            per_page: Some(10),
            ..JobFilters::default()
        };
        let page = reader.job_attempts(&filters).await.unwrap();
        assert_eq!((page.items.len(), page.next_cursor), (10, None));
        assert!(
            page.bounds[0]
                .reason
                .as_deref()
                .unwrap()
                .contains("time_precision")
        );
        let error = reader
            .job_attempts(&JobFilters {
                cursor: Some(cursor),
                ..filters
            })
            .await
            .unwrap_err();
        assert!(error.to_string().contains("time_precision"), "{error}");
    })
    .await;
}

/// The cursor of the first page of ten.
async fn cursor(app: &Application) -> String {
    app.scope(async || {
        Reader::new()
            .job_attempts(&JobFilters {
                per_page: Some(10),
                ..JobFilters::default()
            })
            .await
            .unwrap()
            .next_cursor
            .unwrap()
    })
    .await
}

fn sqlite(name: &str) -> (std::path::PathBuf, Application) {
    let path =
        std::env::temp_dir().join(format!("spinto-pages-{name}-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let app = app(format!("sqlite://{}?mode=rwc", path.display()));
    (path, app)
}

#[laravel::test]
async fn on_sqlite_every_page_together_is_the_list() {
    // One test, because the observation buffer is one per process.
    let (path, app) = sqlite("jobs");
    every_page_together_is_the_list(&app).await;
    a_coarser_connection_says_it_cant_go_on(
        format!("sqlite://{}", path.display()),
        cursor(&app).await,
    )
    .await;
    writes_between_pages_repeat_nothing_and_drop_nothing(&app).await;

    app.scope(async || {
        let reader = Reader::new();
        let page = |per_page| JobFilters {
            per_page: Some(per_page),
            ..JobFilters::default()
        };
        assert_eq!(reader.job_attempts(&page(0)).await.unwrap().per_page, 1);
        assert_eq!(
            reader.job_attempts(&page(5_000)).await.unwrap().per_page,
            MAX
        );

        // A cursor from 0.1.0 was a time alone, which is what lost attempts.
        for cursor in [
            "2026-12-02T05:32:49.273327Z",
            "v1.sk_live_canary",
            "1' or 1=1--",
        ] {
            let error = reader
                .job_attempts(&JobFilters {
                    cursor: Some(cursor.into()),
                    ..JobFilters::default()
                })
                .await
                .unwrap_err();
            assert!(
                matches!(error.downcast_ref(), Some(ReaderError::InvalidFilter(_))),
                "{error}"
            );
            assert!(error.to_string().contains("start from the first page"));
            assert!(!error.to_string().contains(cursor), "{error}");
        }
    })
    .await;
    let _ = std::fs::remove_file(&path);
}

/// Runs, failed jobs and batches page by their tables' primary keys alone, so tied times can't
/// lose a row. The rows here are the test's own, in the runtime's tables of a throwaway database.
#[laravel::test]
async fn lists_that_page_by_a_primary_key_lose_nothing_when_times_tie() {
    let (path, app) = sqlite("keys");
    app.scope(async || {
        let connection = db::default_connection().unwrap();
        connection
            .transaction(workflow_tables::migrate)
            .await
            .unwrap();
        connection.transaction(queue_tables::migrate).await.unwrap();
        let now = laravel::now().timestamp();
        let id = |n: u32| format!("019ae0b2-5c41-7d3a-9e11-3f7c2a8b{n:04x}");
        for n in 0..45 {
            db::table("workflow_runs")
                .insert(values! {
                    id: id(n), workflow: "tests.sign-up", input: "{}", context: "{}",
                    connection: "database", queue: "default", status: "completed",
                    created_at: now, finished_at: now, purge_data: false,
                })
                .await
                .unwrap();
            db::table("failed_jobs")
                .insert(values! {
                    job_id: id(n), connection: "database", queue: "default", payload: "{}",
                    error: "the card was declined", failed_at: now,
                })
                .await
                .unwrap();
            db::table("job_batches")
                .insert(values! {
                    id: id(n), total_jobs: 1, pending_jobs: 1, failed_jobs: 0, options: "{}",
                    created_at: now,
                })
                .await
                .unwrap();
        }
        let expected: Vec<String> = (0..45).rev().map(id).collect();

        for per_page in [1, 2, 7, 22, 44, 45, 100] {
            let (mut runs, mut failed, mut batches) = (Vec::new(), Vec::new(), Vec::new());
            let mut filters = RunFilters {
                per_page: Some(per_page),
                ..RunFilters::default()
            };
            loop {
                let page = Reader::new().runs(&filters).await.unwrap();
                runs.extend(page.items.into_iter().map(|run| run.id));
                filters.cursor = page.next_cursor;
                if filters.cursor.is_none() {
                    break;
                }
            }
            let mut filters = FailedJobFilters {
                per_page: Some(per_page),
                ..FailedJobFilters::default()
            };
            loop {
                let found = Queues::new().failed_jobs(&filters).await.unwrap();
                let page = found.page.as_value().unwrap().clone();
                failed.extend(page.items.into_iter().map(|job| job.job_id));
                filters.cursor = page.next_cursor;
                if filters.cursor.is_none() {
                    break;
                }
            }
            let mut filters = BatchFilters {
                per_page: Some(per_page),
                ..BatchFilters::default()
            };
            loop {
                let page = Queues::new().batches(&filters).await.unwrap();
                batches.extend(page.items.into_iter().map(|batch| batch.id));
                filters.cursor = page.next_cursor;
                if filters.cursor.is_none() {
                    break;
                }
            }
            assert_eq!(runs, expected, "runs, {per_page} per page");
            assert_eq!(failed, expected, "failed jobs, {per_page} per page");
            assert_eq!(batches, expected, "batches, {per_page} per page");
        }

        let canary = "sk_live_canary";
        for error in [
            Reader::new()
                .runs(&RunFilters {
                    cursor: Some(canary.into()),
                    ..RunFilters::default()
                })
                .await
                .unwrap_err(),
            Queues::new()
                .failed_jobs(&FailedJobFilters {
                    cursor: Some(canary.into()),
                    ..FailedJobFilters::default()
                })
                .await
                .unwrap_err(),
            Queues::new()
                .batches(&BatchFilters {
                    cursor: Some(canary.into()),
                    ..BatchFilters::default()
                })
                .await
                .unwrap_err(),
        ] {
            assert!(
                matches!(error.downcast_ref(), Some(ReaderError::InvalidFilter(_))),
                "{error}"
            );
            assert!(!error.to_string().contains(canary), "{error}");
        }
    })
    .await;
    let _ = std::fs::remove_file(&path);
}

#[laravel::test]
#[ignore = "needs PostgreSQL: set SPINTO_PAGINATION_DATABASE_URL to a database this test may wipe"]
async fn on_postgresql_every_page_together_is_the_list() {
    let url = std::env::var("SPINTO_PAGINATION_DATABASE_URL")
        .expect("set SPINTO_PAGINATION_DATABASE_URL to a PostgreSQL database this test may wipe");
    let app = app(url.clone());
    every_page_together_is_the_list(&app).await;
    a_coarser_connection_says_it_cant_go_on(url, cursor(&app).await).await;
    writes_between_pages_repeat_nothing_and_drop_nothing(&app).await;
}
