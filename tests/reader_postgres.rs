//! The reader against real persisted rows. The example application's own `queue:work` process runs
//! the onboarding workflow on PostgreSQL: a run that retries and completes, one that fails for good,
//! one left waiting for approval, one rejected, and one cancelled. The test then compares what the
//! reader returns with the rows and with `workflow:show --json`.
//!
//! It needs PostgreSQL and the example binary, and takes about a minute and a half, so it's ignored
//! by default. It drops and recreates every table in the database it's given:
//!
//! ```shell
//! cargo build
//! SPINTO_READER_DATABASE_URL=postgres://127.0.0.1/spinto_reader \
//!     cargo test --test reader_postgres -- --ignored --nocapture
//! ```
//!
//! With `SPINTO_WRITE_FIXTURES=1`, it also rewrites `tests/fixtures/*.json` from these runs.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use laravel::Application;
use laravel::db::{self, col};
use laravel::foundation::ApplicationBuilder;
use serde_json::Value;
use spinto::contracts::{
    Activity, AttemptOutcome, CheckOutcome, EntryStatus, FrontierKind, GraphNodeKind, Known,
    RunDetail, RunFilters, RunStatus, Source, TimelineKind, WaitState,
};
use spinto::workflows::Reader;

fn database_url() -> String {
    std::env::var("SPINTO_READER_DATABASE_URL")
        .expect("set SPINTO_READER_DATABASE_URL to a PostgreSQL database this test may wipe")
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

fn example_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/onboarding")
}

fn binary() -> PathBuf {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/debug/onboarding");
    assert!(
        binary.exists(),
        "build the example first: `cargo build` at the workspace root"
    );
    binary
}

fn command(args: &[&str]) -> Command {
    let mut command = Command::new(binary());
    command
        .args(args)
        .current_dir(example_dir())
        .env("DB_CONNECTION", "postgres")
        .env("DATABASE_URL", database_url())
        .env("WORKFLOW_STORE", "database")
        .env("QUEUE_CONNECTION", "database")
        .env("LOG_LEVEL", "warn");
    command
}

/// Run an example command and return its standard output.
fn artisan(args: &[&str]) -> String {
    run(args).0
}

/// Run an example command and return its standard output and its messages, which the console
/// writes to standard error.
fn run(args: &[&str]) -> (String, String) {
    let output = command(args).output().expect("the example binary runs");
    assert!(
        output.status.success(),
        "`onboarding {}` failed: {}{}",
        args.join(" "),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// A queue worker that stops when the test ends, even when it fails.
struct Worker(Child);

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Start a demo run, returning its run ID and customer ID.
fn start(failures: u32, pack_seconds: u64) -> (String, i64) {
    let (_, output) = run(&[
        "demo:start",
        "--failures",
        &failures.to_string(),
        "--pack-seconds",
        &pack_seconds.to_string(),
    ]);
    let words: Vec<&str> = output.split_whitespace().collect();
    let run = words
        .iter()
        .find(|word| word.len() == 36 && word.matches('-').count() == 4)
        .unwrap_or_else(|| panic!("no run ID in `{output}`"));
    let customer = words
        .last()
        .and_then(|word| word.trim_end_matches('.').parse().ok())
        .unwrap_or_else(|| panic!("no customer ID in `{output}`"));

    ((*run).to_owned(), customer)
}

fn show(run: &str) -> Value {
    serde_json::from_str(artisan(&["workflow:show", run, "--json"]).trim())
        .expect("workflow:show prints JSON")
}

async fn detail(run: &str) -> RunDetail {
    Reader::new()
        .run(run)
        .await
        .expect("the reader reads the run")
        .expect("the run exists")
}

/// Read the run until `done` holds, for at most `seconds`.
async fn until(
    run: &str,
    seconds: u64,
    what: &str,
    mut done: impl FnMut(&RunDetail) -> bool,
) -> RunDetail {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        let detail = detail(run).await;
        if done(&detail) {
            return detail;
        }
        assert!(
            Instant::now() < deadline,
            "run {run} never got to {what}: it is {:?} at {:?}",
            detail.run.status,
            detail.run.current_entry
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

fn entry<'a>(detail: &'a RunDetail, id: &str) -> &'a spinto::contracts::Entry {
    detail
        .entries
        .iter()
        .find(|entry| entry.id == id)
        .unwrap_or_else(|| panic!("run {} has no entry {id}", detail.run.id))
}

fn timestamp(value: &Value) -> Option<laravel::time::Timestamp> {
    value
        .as_str()
        .map(|text| text.parse().expect("workflow:show prints RFC 3339 times"))
}

/// The reader's record of a run agrees with `workflow:show --json`, entry by entry.
fn assert_matches_cli(detail: &RunDetail, shown: &Value) {
    assert_eq!(shown["id"], detail.run.id);
    assert_eq!(shown["status"], detail.run.status_raw);
    assert_eq!(timestamp(&shown["created_at"]), Some(detail.run.created_at));
    assert_eq!(
        timestamp(&shown["finished_at"]),
        detail.run.finished_at.as_value().copied()
    );
    let steps = shown["steps"].as_array().expect("steps");
    assert_eq!(
        steps.len(),
        detail.entries.len(),
        "entry count of run {}",
        detail.run.id
    );
    for (step, entry) in steps.iter().zip(&detail.entries) {
        assert_eq!(step["kind"], entry.kind_raw);
        assert_eq!(step["name"], entry.name);
        assert_eq!(step["status"], entry.status_raw);
        assert_eq!(step["tries"], entry.tries);
        assert_eq!(timestamp(&step["started_at"]), Some(entry.started_at));
        assert_eq!(
            timestamp(&step["finished_at"]),
            entry.finished_at.as_value().copied()
        );
        // An entry the run abandoned has no scheduled time left, whatever its row still says.
        let wake_at =
            timestamp(&step["wake_at"]).filter(|_| entry.status != EntryStatus::Abandoned);
        assert_eq!(wake_at, entry.wake_at.as_value().copied());
        // The store deleted what would tell of a purged wait, for the runtime's flag too.
        if let Some(timed_out) = entry.timed_out {
            assert_eq!(step["timed_out"], timed_out);
        }
    }
    for (name, value) in shown["attributes"].as_object().expect("attributes") {
        assert_eq!(
            detail.run.attributes.get(name).map(String::as_str),
            value.as_str()
        );
    }
}

fn assert_evidence(detail: &RunDetail) {
    let agreement = detail
        .evidence
        .iter()
        .find(|check| check.id == "runtime-agreement")
        .expect("a runtime agreement check");
    assert_eq!(
        agreement.outcome,
        CheckOutcome::Pass,
        "{}",
        agreement.detail
    );
    let schema = detail
        .evidence
        .iter()
        .find(|check| check.id == "schema")
        .expect("a schema check");
    assert_eq!(schema.outcome, CheckOutcome::Pass, "{}", schema.detail);
}

/// The graph's columns follow the stored times: every entry of a column finished before any entry
/// of a later column started, and each entry after the first in a column started before the
/// column's earlier entries had all finished.
fn assert_graph_matches_times(detail: &RunDetail) {
    let column = |id: &str| {
        detail
            .graph
            .nodes
            .iter()
            .find(|node| node.id == id)
            .map(|node| node.column)
            .unwrap_or_else(|| panic!("no node {id}"))
    };
    for a in &detail.entries {
        for b in &detail.entries {
            if column(&a.id) < column(&b.id) {
                let finished = a.finished_at.as_value().copied();
                assert!(
                    finished.is_some_and(|finished| finished <= b.started_at),
                    "{} is in an earlier column than {} but didn't finish before it started",
                    a.id,
                    b.id
                );
            }
        }
    }
    let mut columns: std::collections::BTreeMap<u32, Vec<&spinto::contracts::Entry>> =
        Default::default();
    for entry in &detail.entries {
        columns.entry(column(&entry.id)).or_default().push(entry);
    }
    for entries in columns.values_mut() {
        entries.sort_by_key(|entry| (entry.started_at, entry.index));
        let mut end = entries[0].finished_at.as_value().copied();
        for entry in &entries[1..] {
            assert!(
                end.is_none_or(|end| entry.started_at < end),
                "{} shares a column without overlapping the entries before it",
                entry.id
            );
            end = match (end, entry.finished_at.as_value().copied()) {
                (Some(end), Some(finished)) => Some(end.max(finished)),
                _ => None,
            };
        }
    }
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

#[laravel::test(app = create)]
#[ignore = "needs PostgreSQL and the example binary; see the module docs"]
async fn the_reader_matches_rows_a_real_worker_wrote() {
    artisan(&["migrate:fresh", "--force", "-n"]);

    let (completed, approved) = start(2, 3);
    let (failed, missing_customer) = start(0, 1);
    let (waiting, _) = start(0, 1);
    let (rejected, rejected_customer) = start(0, 1);
    let (cancelled, _) = start(0, 1);

    // Run `failed` validates a customer who no longer exists, so its first step fails for good.
    db::table("customers")
        .filter(col("id").eq(missing_customer))
        .delete()
        .await
        .expect("the customer is deleted");

    let queued = detail(&completed).await;
    assert_eq!(queued.run.activity, Activity::Queued);
    assert_eq!(queued.graph.frontier.kind, FrontierKind::Queued);
    assert!(queued.entries.is_empty());

    let _worker = Worker(
        command(&["queue:work", "--concurrency", "8", "--sleep", "1"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the worker starts"),
    );

    for run in [&completed, &waiting, &rejected, &cancelled] {
        until(run, 30, "the approval wait", |detail| {
            detail.run.activity == Activity::AwaitingResume
        })
        .await;
    }
    let awaiting = detail(&completed).await;
    assert_eq!(
        awaiting.run.waiting_for,
        [format!("customers.{approved}.approval")]
    );
    assert_eq!(awaiting.graph.frontier.kind, FrontierKind::Suspended);
    assert_eq!(
        awaiting.graph.nodes.last().map(|node| node.kind),
        Some(GraphNodeKind::Frontier)
    );
    assert_eq!(awaiting.waits[0].state, WaitState::Waiting);
    assert!(
        awaiting
            .timeline
            .iter()
            .any(|event| event.kind == TimelineKind::Scheduled
                && event.at > awaiting.run.provenance.read_at),
        "the wait's timeout is scheduled, not shown as having happened"
    );
    assert_matches_cli(&awaiting, &show(&completed));
    assert_evidence(&awaiting);

    artisan(&["demo:approve", &approved.to_string()]);
    artisan(&["demo:approve", &rejected_customer.to_string(), "--reject"]);
    artisan(&[
        "workflow:cancel",
        &cancelled,
        "--reason",
        "the customer closed their account",
    ]);

    let retrying = until(&completed, 30, "a scheduled retry", |detail| {
        detail.run.activity == Activity::RetryScheduled
    })
    .await;
    let provision = entry(&retrying, "step:provision workspace");
    assert_eq!(provision.attempts.len(), 1);
    assert_eq!(
        provision.attempts[0].outcome,
        AttemptOutcome::FailedWillRetry
    );
    assert_eq!(provision.attempts[0].retry_at, provision.wake_at);
    assert!(matches!(provision.error, Known::Value { .. }));
    assert_eq!(retrying.run.tries, Known::value(1));
    assert_matches_cli(&retrying, &show(&completed));
    write_fixture("run-detail.retrying.json", &retrying);

    let mut saw_unrecorded_step = false;
    let sleeping = until(&completed, 60, "the cooling-off sleep", |detail| {
        if detail.run.activity == Activity::Running
            && detail
                .entries
                .iter()
                .all(|entry| entry.name != "build welcome pack")
            && entry(detail, "step:provision workspace").status
                == spinto::contracts::EntryStatus::Completed
        {
            // Once the worker flushes what it observed, Spinto names the step that is running.
            let label = &detail.graph.frontier.label;
            assert!(
                label.contains("isn't recorded until its try ends")
                    || label.contains("A worker is running build welcome pack"),
                "{label}"
            );
            saw_unrecorded_step = true;
        }
        detail.run.activity == Activity::Sleeping
    })
    .await;
    println!("saw the welcome pack running before its row existed: {saw_unrecorded_step}");
    assert_eq!(
        sleeping
            .run
            .current_entry
            .as_value()
            .map(|entry| entry.id.as_str()),
        Some("sleep:cooling-off period")
    );

    let done = until(&completed, 60, "completion", |detail| {
        detail.run.status == RunStatus::Completed
    })
    .await;
    let rejected_run = until(&rejected, 30, "completion", |detail| {
        detail.run.status.has_ended()
    })
    .await;
    let cancelled_run = until(&cancelled, 30, "cancellation", |detail| {
        detail.run.status.has_ended()
    })
    .await;
    let failed_run = until(&failed, 120, "failure", |detail| {
        detail.run.status.has_ended()
    })
    .await;
    let waiting_run = detail(&waiting).await;

    for (run, detail) in [
        (&completed, &done),
        (&rejected, &rejected_run),
        (&cancelled, &cancelled_run),
        (&failed, &failed_run),
        (&waiting, &waiting_run),
    ] {
        assert_matches_cli(detail, &show(run));
        assert_evidence(detail);
        assert_graph_matches_times(detail);
    }

    // The completed run: retries, redaction, overlap, and an end node.
    assert_eq!(done.run.activity, Activity::Finished);
    assert!(done.run.duration_is_final);
    let provision = entry(&done, "step:provision workspace");
    assert_eq!(provision.tries, 3);
    let outcomes: Vec<_> = provision
        .attempts
        .iter()
        .map(|attempt| attempt.outcome)
        .collect();
    assert_eq!(
        outcomes,
        [
            AttemptOutcome::Failed,
            AttemptOutcome::Failed,
            AttemptOutcome::Succeeded
        ]
    );
    // The runtime keeps only the last try's error; Spinto's observer kept the earlier ones.
    let Known::Value { value: first } = &provision.attempts[0].error else {
        panic!(
            "Spinto observed the first try's error: {:?}",
            provision.attempts[0]
        )
    };
    assert!(first.first_line.contains("503"), "{}", first.first_line);
    assert!(matches!(
        provision.attempts[0].finished_at,
        Known::Value { .. }
    ));
    assert_eq!(provision.attempts[0].source, Source::Observation);
    let Known::Value { value: input } = &done.input else {
        panic!("the input is shown: {:?}", done.input)
    };
    assert_eq!(input.json["billing_token"], "[redacted]");
    assert_eq!(input.redacted_paths, ["/billing_token"]);
    let Known::Value { value: account } = &entry(&done, "step:create account").output else {
        panic!("the step's output is shown")
    };
    assert_eq!(account.json["api_key"], "[redacted]");
    assert!(
        account.json["account_id"]
            .as_str()
            .is_some_and(|id| id.starts_with("acct_"))
    );
    let last = done.graph.nodes.last().expect("nodes");
    assert_eq!(
        (last.id.as_str(), last.kind),
        ("run:end", GraphNodeKind::End)
    );
    assert_eq!(done.graph.frontier.kind, FrontierKind::Finished);
    let kinds: Vec<_> = done.timeline.iter().map(|event| event.kind).collect();
    assert!(kinds.contains(&TimelineKind::WaitResumed));
    assert!(kinds.contains(&TimelineKind::SleepScheduled));
    assert_eq!(kinds.last(), Some(&TimelineKind::RunCompleted));
    assert!(
        done.timeline
            .windows(2)
            .all(|pair| pair[0].at <= pair[1].at)
    );
    assert!(
        !kinds.contains(&TimelineKind::Scheduled),
        "a finished run has nothing scheduled"
    );

    // The rejected run took the other branch.
    assert!(
        rejected_run
            .entries
            .iter()
            .any(|entry| entry.name == "notify rejection")
    );
    assert!(
        rejected_run
            .entries
            .iter()
            .all(|entry| entry.name != "provision workspace")
    );

    // The cancelled run keeps its reason, and its wait never ended: the run abandoned it, so it
    // has no timeout left.
    assert_eq!(cancelled_run.run.status, RunStatus::Cancelled);
    let Known::Value { value: reason } = &cancelled_run.run.failure else {
        panic!("the reason is the failure")
    };
    assert_eq!(reason.first_line, "the customer closed their account");
    let left: Vec<_> = cancelled_run
        .entries
        .iter()
        .filter(|entry| entry.status_raw == "pending")
        .collect();
    assert!(!left.is_empty(), "the cancelled run left its wait pending");
    for entry in left {
        assert_eq!(entry.status, EntryStatus::Abandoned, "{}", entry.id);
        assert_eq!(entry.wake_at, Known::None, "{}", entry.id);
    }

    // The failed run failed at its first step, after three tries.
    assert_eq!(failed_run.run.status, RunStatus::Failed);
    assert_eq!(
        failed_run
            .run
            .current_entry
            .as_value()
            .map(|entry| entry.id.as_str()),
        Some("step:validate customer")
    );
    let validate = entry(&failed_run, "step:validate customer");
    let outcomes: Vec<_> = validate
        .attempts
        .iter()
        .map(|attempt| attempt.outcome)
        .collect();
    assert_eq!(
        outcomes,
        [
            AttemptOutcome::Failed,
            AttemptOutcome::Failed,
            AttemptOutcome::FailedFinal
        ]
    );
    assert!(matches!(validate.attempts[2].error, Known::Value { .. }));
    assert!(matches!(failed_run.run.failure, Known::Value { .. }));

    // The waiting run is still at its wait, and the graph doesn't guess past it.
    assert_eq!(waiting_run.run.activity, Activity::AwaitingResume);
    assert_eq!(
        waiting_run.graph.nodes.last().map(|node| node.id.as_str()),
        Some("run:frontier")
    );

    // Lists.
    let reader = Reader::new();
    let page = reader.runs(&RunFilters::default()).await.expect("runs");
    let ids: Vec<&str> = page.items.iter().map(|run| run.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            cancelled.as_str(),
            rejected.as_str(),
            waiting.as_str(),
            failed.as_str(),
            completed.as_str()
        ]
    );
    assert_eq!(page.total, Known::value(5));
    assert_eq!(page.next_cursor, None);

    let first = reader
        .runs(&RunFilters {
            per_page: Some(2),
            ..RunFilters::default()
        })
        .await
        .expect("runs");
    assert_eq!(first.items.len(), 2);
    let second = reader
        .runs(&RunFilters {
            per_page: Some(2),
            cursor: first.next_cursor.clone(),
            ..RunFilters::default()
        })
        .await
        .expect("runs");
    assert_eq!(second.items[0].id, waiting);

    let failures = reader
        .failures(&RunFilters::default())
        .await
        .expect("failures");
    assert_eq!(
        failures
            .items
            .iter()
            .map(|run| run.id.as_str())
            .collect::<Vec<_>>(),
        [failed.as_str()]
    );
    let waiting_list = reader
        .waiting(&RunFilters::default())
        .await
        .expect("waiting");
    assert_eq!(
        waiting_list
            .items
            .iter()
            .map(|run| run.id.as_str())
            .collect::<Vec<_>>(),
        [waiting.as_str()]
    );
    assert_eq!(waiting_list.items[0].activity, Activity::AwaitingResume);

    let by_status = reader
        .runs(&RunFilters {
            status: Some("completed".into()),
            ..RunFilters::default()
        })
        .await
        .expect("runs");
    assert_eq!(by_status.items.len(), 2);
    let by_attribute = reader
        .runs(&RunFilters {
            attribute: Some(format!("customer={approved}")),
            ..RunFilters::default()
        })
        .await
        .expect("runs");
    assert_eq!(
        by_attribute
            .items
            .iter()
            .map(|run| run.id.as_str())
            .collect::<Vec<_>>(),
        [completed.as_str()]
    );
    let by_prefix = reader
        .runs(&RunFilters {
            search: Some(failed[..13].to_owned()),
            ..RunFilters::default()
        })
        .await
        .expect("runs");
    assert!(by_prefix.items.iter().any(|run| run.id == failed));
    let in_range = reader
        .runs(&RunFilters {
            range: Some("1h".into()),
            ..RunFilters::default()
        })
        .await
        .expect("runs");
    assert_eq!(in_range.items.len(), 5);

    let overview = reader.overview("24h").await.expect("overview");
    assert_eq!(overview.created_by_status["completed"], 2);
    assert_eq!(overview.created_by_status["failed"], 1);
    assert_eq!(overview.created_by_status["cancelled"], 1);
    assert_eq!(overview.created_by_status["waiting"], 1);
    assert_eq!(overview.active_by_activity["awaitingResume"], 1);
    assert_eq!(overview.retried_steps, 2);
    assert_eq!(overview.durations.count, 4);
    assert_eq!(overview.recent_failures.len(), 1);
    assert_eq!(overview.recent_runs.len(), 5);
    assert_eq!(overview.workflows[0].workflow, "customers.onboard");
    assert!(!overview.aggregation.is_empty());

    let definitions = reader.definitions().await.expect("definitions");
    assert_eq!(definitions.len(), 1);
    let onboard = &definitions[0];
    assert_eq!(onboard.runs, 5);
    assert_eq!(
        onboard.observed_entries.first().map(String::as_str),
        Some("validate customer")
    );
    assert!(
        onboard
            .observed_entries
            .iter()
            .any(|name| name == "notify rejection")
    );
    assert!(
        onboard
            .observed_entries
            .iter()
            .all(|name| !name.contains(".approval"))
    );

    let capabilities = reader.capabilities().await.expect("capabilities");
    assert_eq!(capabilities.schema.outcome, CheckOutcome::Pass);
    assert_eq!(capabilities.listing, Known::value(true));

    write_fixture("run-detail.completed.json", &done);
    write_fixture("run-detail.waiting.json", &waiting_run);
    write_fixture("run-detail.failed.json", &failed_run);
    write_fixture("runs.page.json", &page);
    write_fixture("overview.json", &overview);
    write_fixture("workflows.json", &definitions);
    write_fixture("capabilities.json", &capabilities);
}
