//! The queue reader against rows a real worker wrote. The example's `demo:batch` dispatches a
//! batch of four contact imports on PostgreSQL, with a hidden context value, and the example's
//! own `queue:work` runs it: one part fails for good, the others succeed. Before the worker
//! starts, while it is in the middle of the batch, and after it finishes, the test compares what
//! [`Queues`] returns with the raw rows, with `queue:failed` and with `laravel::queue::find_batch`,
//! then reads the same records through `spinto:mcp`.
//!
//! It needs PostgreSQL and the example binary, takes about half a minute, and drops and
//! recreates every table in the database it's given, so it's ignored by default:
//!
//! ```shell
//! cargo build
//! SPINTO_QUEUES_DATABASE_URL=postgres://127.0.0.1/spinto_queues_1 \
//!     cargo test --test queues_postgres -- --ignored --nocapture
//! ```
//!
//! With `SPINTO_WRITE_FIXTURES=1`, it also rewrites `tests/fixtures/queues.*.json` and
//! `tests/fixtures/capabilities.json`. With `SPINTO_EVIDENCE_DIR=<dir>`, it writes each stage's
//! records, rows and command output there.

#![cfg(feature = "mcp")]

mod mcp_support;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use laravel::Application;
use laravel::db::{self, col};
use laravel::foundation::ApplicationBuilder;
use laravel::queue::BatchId;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use spinto::contracts::queues::{
    BatchDetail, BatchFilters, BatchState, FailedJob, FailedJobFilters, FailedJobs, MemberStatus,
    PlatformKind, QueueDepth, SizeAccuracy,
};
use spinto::contracts::{CheckOutcome, Known, Source};
use spinto::queues::Queues;
use spinto::workflows::Reader;

/// What `demo:batch` puts in the dispatching context's hidden values. Nothing Spinto returns may
/// contain either.
const HIDDEN: [&str; 2] = ["import_signing_secret", "hidden-import-value-5c1e"];

fn database_url() -> String {
    std::env::var("SPINTO_QUEUES_DATABASE_URL")
        .expect("set SPINTO_QUEUES_DATABASE_URL to a PostgreSQL database this test may wipe")
}

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(spinto::Spinto::new());
        })
        .with_envs([
            ("DB_CONNECTION", "postgres".to_owned()),
            ("DATABASE_URL", database_url()),
            ("WORKFLOW_STORE", "database".to_owned()),
            ("QUEUE_CONNECTION", "database".to_owned()),
        ])
}

fn create() -> Application {
    configure().create()
}

fn envs() -> [(&'static str, String); 5] {
    [
        ("DB_CONNECTION", "postgres".to_owned()),
        ("DATABASE_URL", database_url()),
        ("WORKFLOW_STORE", "database".to_owned()),
        ("QUEUE_CONNECTION", "database".to_owned()),
        ("LOG_LEVEL", "warn".to_owned()),
    ]
}

fn command(args: &[&str]) -> Command {
    let mut command = mcp_support::example(&[]);
    command.args(args).envs(envs());
    command
}

/// Run an example command and return its standard output and standard error together.
fn run(args: &[&str]) -> String {
    let output = command(args).output().expect("the example binary runs");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.status.success(),
        "`onboarding {}` failed: {text}",
        args.join(" ")
    );
    text
}

struct Worker(Child);

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn evidence(name: &str, value: &impl serde::Serialize) {
    let Some(dir) = std::env::var_os("SPINTO_EVIDENCE_DIR") else {
        return;
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("the evidence directory exists");
    let json = serde_json::to_string_pretty(value).expect("serializes");
    std::fs::write(dir.join(name), format!("{json}\n")).expect("the evidence is written");
}

fn write_fixture(name: &str, value: &impl serde::Serialize) {
    if std::env::var("SPINTO_WRITE_FIXTURES").is_err() {
        return;
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let json = serde_json::to_string_pretty(value).expect("contracts serialize");
    std::fs::write(&path, format!("{json}\n")).expect("the fixture is written");
    println!("wrote {}", path.display());
}

fn assert_no_hidden_context(surface: &str, value: &impl serde::Serialize) {
    let text = serde_json::to_string(value).expect("serializes");
    for hidden in HIDDEN {
        assert!(!text.contains(hidden), "{surface} shows `{hidden}`");
    }
    assert!(
        !text.contains("hidden_context"),
        "{surface} names hidden_context"
    );
}

/// The `jobs` rows, as the database driver's `sizes` would count them at `now`.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
struct RawSizes {
    pending: u64,
    delayed: u64,
    reserved: u64,
    oldest_pending: Option<Timestamp>,
}

async fn raw_jobs() -> (Vec<Value>, RawSizes) {
    let now = laravel::now().timestamp();
    let lease_start = now
        .checked_sub(laravel::queue::LEASE)
        .expect("a lease start");
    let rows: Vec<(i64, String, Option<Timestamp>, Timestamp, Timestamp, String)> =
        db::table("jobs")
            .select([
                "id",
                "queue",
                "reserved_at",
                "available_at",
                "created_at",
                "payload",
            ])
            .order_by("id")
            .get()
            .await
            .expect("jobs rows");
    let pending: Vec<_> = rows
        .iter()
        .filter(|(_, _, reserved, available, _, _)| match reserved {
            None => *available <= now,
            Some(reserved) => *reserved <= lease_start,
        })
        .collect();
    let sizes = RawSizes {
        pending: pending.len() as u64,
        delayed: rows
            .iter()
            .filter(|(_, _, reserved, available, _, _)| reserved.is_none() && *available > now)
            .count() as u64,
        reserved: rows
            .iter()
            .filter(|(_, _, reserved, _, _, _)| reserved.is_some_and(|at| at > lease_start))
            .count() as u64,
        oldest_pending: pending.first().map(|(_, _, _, _, created, _)| *created),
    };
    let rows = rows
        .into_iter()
        .map(|(id, queue, reserved_at, available_at, created_at, payload)| {
            json!({ "id": id, "queue": queue, "reserved_at": reserved_at, "available_at": available_at, "created_at": created_at, "payload": payload })
        })
        .collect();

    (rows, sizes)
}

fn spinto_sizes(depth: &QueueDepth) -> RawSizes {
    let count = |known: &Known<u64>| *known.as_value().expect("the database driver counts");
    RawSizes {
        pending: count(&depth.pending),
        delayed: count(&depth.delayed),
        reserved: count(&depth.reserved),
        oldest_pending: depth.oldest_pending_at.as_value().copied(),
    }
}

/// Spinto's `database:default` depth and the raw rows' counts, read until a worker doesn't
/// change the rows between the two reads. Spinto reuses a driver's answer for a second.
async fn agreeing_depth() -> (QueueDepth, Vec<Value>, RawSizes) {
    for _ in 0..80 {
        let depths = Queues::new().depths().await;
        let depth = depths
            .into_iter()
            .find(|depth| depth.connection == "database")
            .expect("the database connection");
        let (rows, raw) = raw_jobs().await;
        if spinto_sizes(&depth) == raw {
            return (depth, rows, raw);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("Spinto's queue sizes never agreed with the jobs rows");
}

async fn raw_failed() -> Vec<Value> {
    let rows: Vec<(i64, String, String, String, String, String, Timestamp)> =
        db::table("failed_jobs")
            .select([
                "id",
                "job_id",
                "connection",
                "queue",
                "payload",
                "error",
                "failed_at",
            ])
            .order_by(col("id").desc())
            .get()
            .await
            .expect("failed_jobs rows");

    rows.into_iter()
        .map(|(id, job_id, connection, queue, payload, error, failed_at)| {
            json!({ "id": id, "job_id": job_id, "connection": connection, "queue": queue, "payload": payload, "error": error, "failed_at": failed_at })
        })
        .collect()
}

/// `queue:failed`'s table rows: ID, `connection:queue`, job name and failure time.
fn queue_failed() -> (String, Vec<Vec<String>>) {
    let output = run(&["queue:failed"]);
    let rows = output
        .lines()
        .filter(|line| line.len() > 36 && line.as_bytes()[8] == b'-' && line.as_bytes()[13] == b'-')
        .map(|line| {
            let mut parts = line.split_whitespace();
            let id = parts.next().unwrap_or_default().to_owned();
            let queue = parts.next().unwrap_or_default().to_owned();
            let job = parts.next().unwrap_or_default().to_owned();
            let failed_at = parts.collect::<Vec<_>>().join(" ");
            vec![id, queue, job, failed_at]
        })
        .collect();
    (output, rows)
}

fn page(failed: &FailedJobs) -> &[FailedJob] {
    match &failed.page {
        Known::Value { value } => &value.items,
        other => panic!("the failed jobs aren't listed: {other:?}"),
    }
}

/// The failed jobs agree with the rows and with `queue:failed`.
fn assert_failed_jobs(failed: &FailedJobs, rows: &[Value], cli: &[Vec<String>]) {
    let items = page(failed);
    assert_eq!(items.len(), rows.len(), "one record per failed_jobs row");
    assert_eq!(cli.len(), rows.len(), "queue:failed lists every row");
    for ((job, row), listed) in items.iter().zip(rows).zip(cli) {
        assert_eq!(json!(job.id), row["id"]);
        assert_eq!(json!(job.job_id), row["job_id"]);
        assert_eq!(json!(job.connection), row["connection"]);
        assert_eq!(json!(job.queue), row["queue"]);
        assert_eq!(json!(job.failed_at), row["failed_at"]);
        assert_eq!(job.provenance.source, Source::QueueStore);
        assert_eq!(job.provenance.key, Some(format!("id={}", job.id)));

        assert_eq!(listed[0], job.job_id, "queue:failed's ID is the job ID");
        assert_eq!(listed[1], format!("{}:{}", job.connection, job.queue));
        assert_eq!(Some(&listed[2]), job.name.as_value());
        assert_eq!(
            listed[3],
            job.failed_at.strftime("%Y-%m-%d %H:%M:%S").to_string()
        );
        assert_eq!(
            job.error.first_line,
            row["error"]
                .as_str()
                .expect("an error")
                .lines()
                .next()
                .expect("a line")
        );
        assert!(
            row["payload"]
                .as_str()
                .is_some_and(|payload| HIDDEN.iter().all(|hidden| payload.contains(hidden))),
            "the stored payload holds the hidden context, so removing it is what keeps it out"
        );
    }
}

/// A `job_batches` row: ID, name, the three counts, options, and the three times.
type RawBatch = (
    String,
    Option<String>,
    i64,
    i64,
    i64,
    String,
    Timestamp,
    Option<Timestamp>,
    Option<Timestamp>,
);

async fn raw_batch(id: &str) -> (Value, Vec<(String, String)>) {
    let row: Option<RawBatch> = db::table("job_batches")
        .filter(col("id").eq(id))
        .select([
            "id",
            "name",
            "total_jobs",
            "pending_jobs",
            "failed_jobs",
            "options",
            "created_at",
            "cancelled_at",
            "finished_at",
        ])
        .first()
        .await
        .expect("the batch row");
    let (id, name, total, pending, failed, options, created_at, cancelled_at, finished_at) =
        row.expect("the batch exists");
    let members: Vec<(String, String)> = db::table("job_batch_jobs")
        .filter(col("batch_id").eq(id.as_str()))
        .select(["job_id", "status"])
        .order_by("job_id")
        .get()
        .await
        .expect("member rows");

    (
        json!({ "id": id, "name": name, "total_jobs": total, "pending_jobs": pending, "failed_jobs": failed, "options": options, "created_at": created_at, "cancelled_at": cancelled_at, "finished_at": finished_at }),
        members,
    )
}

/// The batch agrees with its rows, with `find_batch`, and with its own evidence checks. Read until
/// a worker doesn't settle a member between the reads.
async fn agreeing_batch(id: &str) -> (BatchDetail, Value, Vec<(String, String)>, Value) {
    let batch_id: BatchId = id.parse().expect("a batch ID");
    for _ in 0..40 {
        let detail = Queues::new()
            .batch(id)
            .await
            .expect("the batch is read")
            .expect("the batch exists");
        let (row, members) = raw_batch(id).await;
        let found = laravel::queue::find_batch(batch_id)
            .await
            .expect("find_batch")
            .expect("find_batch finds the batch");
        let found = serde_json::to_value(&found).expect("a batch serializes");
        let batch = &detail.batch;
        let listed: Vec<(String, String)> = detail
            .members
            .iter()
            .map(|member| (member.job_id.clone(), member.status_raw.clone()))
            .collect();
        let agrees = json!(batch.total_jobs) == row["total_jobs"]
            && json!(batch.pending_jobs + batch.failed_jobs) == row["pending_jobs"]
            && json!(batch.failed_jobs) == row["failed_jobs"]
            && json!(batch.finished_at.as_value()) == row["finished_at"]
            && json!(batch.total_jobs) == found["total_jobs"]
            && json!(batch.pending_jobs + batch.failed_jobs) == found["pending_jobs"]
            && json!(batch.failed_jobs) == found["failed_jobs"]
            && json!(batch.processed_jobs) == found["processed_jobs"]
            && json!(batch.finished_at.as_value()) == found["finished_at"]
            && listed == members;
        if agrees {
            assert_eq!(json!(batch.name.as_value()), row["name"]);
            assert_eq!(json!(batch.created_at), row["created_at"]);
            assert_eq!(json!(batch.created_at), found["created_at"]);
            assert_eq!(json!(batch.cancelled_at.as_value()), found["cancelled_at"]);
            for check in &detail.evidence {
                assert_eq!(
                    check.outcome,
                    CheckOutcome::Pass,
                    "{}: {}",
                    check.id,
                    check.detail
                );
            }
            assert_eq!(
                detail
                    .evidence
                    .iter()
                    .map(|check| check.id.as_str())
                    .collect::<Vec<_>>(),
                ["runtime-agreement", "members-agreement"]
            );
            return (detail, row, members, found);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("Spinto's batch never agreed with the rows and find_batch");
}

async fn until<T>(what: &str, limit: Duration, mut check: impl AsyncFnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(value) = check().await {
            return value;
        }
        assert!(started.elapsed() < limit, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Every record at one stage, compared with the rows, `queue:failed` and `find_batch`.
async fn stage(name: &str, batch: &str) -> (QueueDepth, FailedJobs, BatchDetail) {
    let (depth, jobs, raw_sizes) = agreeing_depth().await;
    assert_eq!(depth.accuracy, Known::value(SizeAccuracy::Exact));
    assert!(depth.is_default);

    let failed = Queues::new()
        .failed_jobs(&FailedJobFilters::default())
        .await
        .expect("the failed jobs are read");
    let failed_rows = raw_failed().await;
    let (failed_output, failed_cli) = queue_failed();
    assert_failed_jobs(&failed, &failed_rows, &failed_cli);
    for listed in failed
        .page
        .as_value()
        .map_or(&[][..], |page| &page.items[..])
    {
        let mut one = Queues::new()
            .failed_job(listed.id)
            .await
            .expect("one failed job is read")
            .expect("the listed failed job is found by its id");
        one.provenance.read_at = listed.provenance.read_at;
        assert_eq!(
            &one, listed,
            "a failed job reads the same alone as in the list"
        );
    }
    assert_eq!(
        Queues::new()
            .failed_job(i64::MAX)
            .await
            .expect("a missing row is read"),
        None
    );

    let (detail, batch_row, members, found) = agreeing_batch(batch).await;

    for (surface, value) in [
        ("the queue depth", serde_json::to_value(&depth).unwrap()),
        ("the failed jobs", serde_json::to_value(&failed).unwrap()),
        ("the batch", serde_json::to_value(&detail).unwrap()),
    ] {
        assert_no_hidden_context(surface, &value);
    }

    evidence(
        &format!("{name}.json"),
        &json!({
            "stage": name,
            "spinto": { "depth": depth, "failedJobs": failed, "batch": detail },
            "runtime": { "find_batch": found, "queue:failed": failed_output, "sizes_from_rows": raw_sizes },
            "rows": { "jobs": jobs, "failed_jobs": failed_rows, "job_batches": batch_row, "job_batch_jobs": members },
        }),
    );
    println!(
        "{name}: pending {:?} reserved {:?}, failed jobs {}, batch {:?} with {} pending and {} failed",
        depth.pending,
        depth.reserved,
        page(&failed).len(),
        detail.batch.state,
        detail.batch.pending_jobs,
        detail.batch.failed_jobs
    );

    (depth, failed, detail)
}

#[laravel::test(app = create)]
#[ignore = "needs PostgreSQL and the example binary; see the module docs"]
async fn the_queue_reader_matches_rows_a_real_worker_wrote() {
    run(&["migrate:fresh", "--force", "-n"]);
    let dispatched = run(&[
        "demo:batch",
        "--parts",
        "4",
        "--failing-part",
        "2",
        "--seconds",
        "4",
    ]);
    let batch = dispatched
        .split_whitespace()
        .find(|word| word.len() == 36 && word.matches('-').count() == 4)
        .unwrap_or_else(|| panic!("no batch ID in `{dispatched}`"))
        .to_owned();

    // Before a worker starts: four pending jobs, no failures, nothing processed.
    let (depth, failed, detail) = stage("1-before-worker", &batch).await;
    assert_eq!(depth.pending, Known::value(4));
    assert_eq!(depth.reserved, Known::value(0));
    assert!(depth.oldest_pending_at.as_value().is_some());
    assert!(page(&failed).is_empty());
    assert_eq!(detail.batch.state, BatchState::InProgress);
    assert_eq!(
        (
            detail.batch.total_jobs,
            detail.batch.pending_jobs,
            detail.batch.failed_jobs
        ),
        (4, 4, 0)
    );
    assert_eq!(detail.batch.allow_failures, Known::value(true));
    assert!(detail.actions.is_empty(), "nothing to retry or prune yet");

    let _worker = Worker(
        command(&["queue:work", "--sleep", "1"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the worker starts"),
    );

    // Mid-batch: the failing part has failed and a later part is running.
    until(
        "the failing part to fail",
        Duration::from_secs(40),
        async || {
            let failed: u64 = db::table("failed_jobs").count().await.ok()?;
            (failed == 1).then_some(())
        },
    )
    .await;
    let (depth, failed, detail) = stage("2-mid-batch", &batch).await;
    assert_eq!(
        detail.batch.state,
        BatchState::InProgress,
        "the batch ended before the mid-batch read"
    );
    assert_eq!(detail.batch.failed_jobs, 1);
    assert!(detail.batch.pending_jobs >= 1);
    assert!(
        detail
            .members
            .iter()
            .any(|member| member.status == MemberStatus::Pending)
    );
    assert!(
        *depth.pending.as_value().unwrap() + *depth.reserved.as_value().unwrap() >= 1,
        "a part is still queued or running"
    );
    let failed_job = page(&failed)[0].clone();
    assert_eq!(failed_job.batch_id, Known::value(batch.clone()));
    assert!(
        detail
            .members
            .iter()
            .any(|member| member.job_id == failed_job.job_id
                && member.status == MemberStatus::Failed),
        "the failed job is the batch's failed member"
    );
    assert!(
        failed_job
            .error
            .first_line
            .contains("isn't an email address")
    );
    let mid_depth = depth.clone();
    let mid_batch = detail.clone();

    // After: every part has run; the failure stays counted until a retry succeeds.
    until("the batch to finish", Duration::from_secs(60), async || {
        let finished: Option<Timestamp> = db::table("job_batches")
            .filter(col("id").eq(batch.as_str()))
            .value("finished_at")
            .await
            .ok()?;
        finished.map(|_| ())
    })
    .await;
    let (depth, failed, detail) = stage("3-after", &batch).await;
    assert_eq!(depth.pending, Known::value(0));
    assert_eq!(depth.reserved, Known::value(0));
    assert_eq!(depth.oldest_pending_at, Known::None);
    assert_eq!(page(&failed).len(), 1);
    assert_eq!(detail.batch.state, BatchState::Finished);
    assert_eq!(
        (
            detail.batch.total_jobs,
            detail.batch.pending_jobs,
            detail.batch.failed_jobs,
            detail.batch.processed_jobs
        ),
        (4, 0, 1, 3),
        "a finished batch has nothing still to run"
    );
    let commands: Vec<_> = detail
        .actions
        .iter()
        .filter_map(|action| action.cli_equivalent.clone())
        .collect();
    assert_eq!(
        commands,
        [
            format!("queue:retry-batch {batch}"),
            "queue:prune-batches --hours=24".to_owned()
        ]
    );

    let batches = Queues::new()
        .batches(&BatchFilters::default())
        .await
        .expect("the batches are listed");
    assert_eq!(batches.items.len(), 1);
    let mut listed = batches.items[0].clone();
    listed.provenance.read_at = detail.batch.provenance.read_at;
    assert_eq!(listed, detail.batch);
    assert_eq!(batches.total, Known::value(1));

    // A cloud filter never lists the table; an unknown cursor is refused.
    let cloudless = Queues::new()
        .failed_jobs(&FailedJobFilters {
            connection: Some("database".into()),
            queue: Some("default".into()),
            ..FailedJobFilters::default()
        })
        .await
        .expect("filtered");
    assert_eq!(page(&cloudless).len(), 1);
    assert!(matches!(failed.cloud, Known::Unsupported { .. }));
    assert!(
        Queues::new()
            .failed_jobs(&FailedJobFilters {
                cursor: Some("not-an-id".into()),
                ..FailedJobFilters::default()
            })
            .await
            .is_err()
    );

    let capabilities = Reader::new().capabilities().await.expect("capabilities");
    let queues = &capabilities.queues;
    let size = |connection: &str| {
        queues
            .sizes
            .iter()
            .find(|size| size.connection == connection)
            .unwrap_or_else(|| panic!("{connection} is listed"))
            .accuracy
            .clone()
    };
    assert_eq!(size("database"), Known::value(SizeAccuracy::Exact));
    assert!(matches!(size("sync"), Known::Unsupported { .. }));
    // The example isn't built with the `redis` or `sqs` features, which asking them found out.
    assert!(matches!(size("redis"), Known::Unsupported { .. }));
    assert!(matches!(size("sqs"), Known::Unsupported { .. }));
    // `migrate` creates Spinto's observations table with the application's own tables.
    for source in [&queues.failed_jobs, &queues.batches, &queues.job_history] {
        assert_eq!(
            source.as_value().expect("readable").schema.outcome,
            CheckOutcome::Pass
        );
    }
    assert!(matches!(
        queues.cloud_failed_jobs,
        Known::Unsupported { .. }
    ));
    assert_eq!(queues.platform.kind, PlatformKind::SelfHosted);
    evidence("4-capabilities.json", &capabilities);

    // The same records over MCP, with the same redaction.
    let mut mcp = mcp_support::Stdio::start(
        &envs()
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect::<Vec<_>>(),
    );
    mcp.initialize();
    let queues_answer = mcp.call("list_queues", json!({ "queues": ["database:emails"] }));
    let failed_answer = mcp.call("list_failed_jobs", json!({ "payloads": true }));
    let batch_answer = mcp.call("inspect_batch", json!({ "batch_id": batch }));
    let missing_answer = mcp.call(
        "inspect_batch",
        json!({ "batch_id": "01a2351e-0000-7000-8000-000000000000" }),
    );
    let capabilities_answer = mcp.call("get_runtime_capabilities", json!({}));
    let transcript = mcp.transcript.join("\n");
    assert!(mcp.close().success());

    let listed = mcp_support::structured(&queues_answer)["result"]
        .as_array()
        .expect("queues")
        .clone();
    let database = listed
        .iter()
        .find(|depth| depth["connection"] == "database" && depth["queue"] == "default")
        .expect("database:default");
    assert_eq!(database["pending"], json!({ "state": "value", "value": 0 }));
    assert!(listed.iter().any(|depth| depth["queue"] == "emails"));
    let failed_mcp = &mcp_support::structured(&failed_answer)["result"];
    assert_eq!(
        failed_mcp["page"]["value"]["items"][0]["jobId"],
        json!(failed_job.job_id)
    );
    assert_eq!(
        failed_mcp["page"]["value"]["items"][0]["payload"]["state"],
        "value"
    );
    assert_eq!(
        mcp_support::structured(&batch_answer)["result"]["batch"],
        serde_json::to_value(&detail.batch)
            .map(|mut batch| {
                batch["provenance"]["readAt"] = mcp_support::structured(&batch_answer)["result"]["batch"]["provenance"]["readAt"].clone();
                batch
            })
            .unwrap()
    );
    assert_eq!(missing_answer["isError"], true);
    assert!(
        mcp_support::text(&capabilities_answer).contains("Queue sizes: database (database): exact")
    );
    for hidden in HIDDEN {
        assert!(!transcript.contains(hidden), "MCP shows `{hidden}`");
    }
    assert!(!transcript.contains("hidden_context"));
    evidence(
        "5-mcp.json",
        &json!({
            "list_queues": queues_answer,
            "list_failed_jobs": failed_answer,
            "inspect_batch": batch_answer,
            "inspect_batch (missing)": missing_answer,
            "get_runtime_capabilities": capabilities_answer,
        }),
    );

    write_fixture("queues.depths.json", &vec![mid_depth]);
    write_fixture("queues.failed-jobs.json", &failed);
    write_fixture("queues.batches.json", &batches);
    write_fixture("queues.batch.in-progress.json", &mid_batch);
    write_fixture("queues.batch.finished.json", &detail);
    write_fixture("capabilities.json", &capabilities);
}
