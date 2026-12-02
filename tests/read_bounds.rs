//! What a read says when a limit cuts it: one below each limit, at it, and one above.
//!
//! The rows are the test's own, in the runtime's and Spinto's tables of throwaway SQLite databases.
//! They prove how Spinto reads tables, not what a worker writes.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use laravel::config::database::ConnectionConfig;
use laravel::db::{self, values};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
#[cfg(feature = "mcp")]
use serde_json::{Value, json};
use spinto::checks::{Behavior, Verdict, evaluate};
use spinto::contracts::evidence::{Completeness, GapKind, ObservationAvailability, ReadBound};
use spinto::contracts::{
    Activity, CheckOutcome, EntryStatus, Known, RunDetail, RunFilters, TimelineKind,
};
use spinto::observations::rows::ObservationRow;
use spinto::observations::{JobFilters, flush, record};
use spinto::queues::Queues;
use spinto::workflows::Reader;

mod workflow_tables {
    laravel::workflow::tables!();
}

mod queue_tables {
    laravel::queue::tables!();
}

/// A run's ID: run `n` is newer than run `n - 1`.
fn id(n: u32) -> String {
    format!("019ae0b2-5c41-7d3a-9e11-3f7c{n:08x}")
}

fn ago(ms: i64) -> Timestamp {
    Timestamp::from_microsecond(laravel::now().timestamp().as_microsecond() - ms * 1_000).unwrap()
}

/// How the last entry of a run stands.
#[derive(Clone, Copy, PartialEq)]
enum Last {
    Completed,
    Failed,
    Asleep,
}

/// A run of `workflow` with `entries` entries, the last one as given.
async fn run(n: u32, workflow: &str, entries: usize, last: Last) {
    let wakes = (last == Last::Asleep).then(|| ago(-3_600_000));
    let ended = last != Last::Asleep;
    db::table("workflow_runs")
        .insert(values! {
            id: id(n), workflow: workflow, input: "{}", context: "{}", connection: "database",
            queue: "default", status: if ended { "completed" } else { "waiting" },
            created_at: ago(entries as i64 + 10), finished_at: ended.then(|| ago(0)),
            wake_at: wakes, purge_data: false,
        })
        .await
        .unwrap();
    let rows: Vec<_> = (0..entries)
        .map(|index| {
            let this = if index + 1 == entries {
                last
            } else {
                Last::Completed
            };
            let at = ago((entries - index) as i64);
            let pending = this == Last::Asleep;
            values! {
                run_id: id(n), kind: if pending { "sleep" } else { "step" },
                name: format!("entry {index}"),
                status: match this {
                    Last::Completed => "completed",
                    Last::Failed => "failed",
                    Last::Asleep => "pending",
                },
                tries: i64::from(!pending), started_at: at, finished_at: (!pending).then_some(at),
                wake_at: wakes.filter(|_| pending),
            }
        })
        .collect();
    for chunk in rows.chunks(1_000) {
        db::table("workflow_steps")
            .insert(chunk.to_vec())
            .await
            .unwrap();
    }
}

const TOKEN: &str = "bounds-test-token";

struct Database(PathBuf);

impl Drop for Database {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// An application on the SQLite file, with its connection's `time_precision`.
fn connect(path: &Path, time_precision: u8) -> Application {
    let url = format!("sqlite://{}?mode=rwc", path.display());
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("WORKFLOW_STORE", "database"),
            ("APP_URL", "http://localhost"),
            ("SPINTO_MCP_TOKEN", TOKEN),
        ])
        .with_config(move |config, _| {
            let mut connection = ConnectionConfig::new(url);
            connection.time_precision = time_precision;
            config.database.default = "primary".into();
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

/// An application with the runtime's and Spinto's tables in a SQLite file of its own.
async fn app(name: &str) -> (Database, Application) {
    let path = std::env::temp_dir().join(format!(
        "spinto-bounds-{name}-{}.sqlite",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    let app = connect(&path, 6);
    app.command("migrate").await.assert_exit_code(0);
    app.scope(async || {
        db::default_connection()
            .unwrap()
            .transaction(workflow_tables::migrate)
            .await
            .unwrap();
    })
    .await;

    (Database(path), app)
}

async fn detail(n: u32) -> RunDetail {
    Reader::new().run(&id(n)).await.unwrap().unwrap()
}

fn bound<'a>(bounds: &'a [ReadBound], id: &str) -> &'a ReadBound {
    bounds
        .iter()
        .find(|bound| bound.id == id)
        .unwrap_or_else(|| panic!("no `{id}` bound in {bounds:?}"))
}

fn check(detail: &RunDetail, id: &str) -> Option<CheckOutcome> {
    detail
        .evidence
        .iter()
        .find(|check| check.id == id)
        .map(|check| check.outcome)
}

/// Passes when no entry failed, and fails when `entry 0` isn't there.
fn behaviors() -> [Behavior; 2] {
    let judge = |holds: bool| {
        Verdict::new(
            if holds {
                CheckOutcome::Pass
            } else {
                CheckOutcome::Fail
            },
            "it to hold",
            Known::value(holds.to_string()),
        )
    };

    [
        Behavior::new("tests.long", "no entry fails", move |detail| {
            judge(
                detail
                    .entries
                    .iter()
                    .all(|entry| entry.status != EntryStatus::Failed),
            )
        }),
        Behavior::new("tests.long", "entry 0 runs", move |detail| {
            judge(detail.entries.iter().any(|entry| entry.name == "entry 0"))
        }),
    ]
}

#[laravel::test]
async fn a_journal_past_the_limit_never_looks_whole() {
    let (_database, app) = app("journal").await;
    app.scope(async || {
        // One below the limit, and at it: nothing is missing, and nothing says so.
        for (n, entries) in [(1, 1_999), (2, 2_000)] {
            run(n, "tests.long", entries, Last::Asleep).await;
            let read = detail(n).await;
            let journal = bound(&read.facts.evidence.bounds, "journal");
            assert_eq!(read.entries.len(), entries);
            assert_eq!(journal.completeness, Completeness::Complete);
            assert_eq!(journal.total, Known::value(entries as u64));
            assert_eq!(read.facts.evidence.completeness, Completeness::Complete);
            assert_eq!(check(&read, "journal-limit"), None);
            assert_eq!(read.facts.reconciliation.outcome, CheckOutcome::Pass);
            assert!(read.graph.nodes.iter().all(|node| node.id != "run:unread"));
            assert_eq!(evaluate(&behaviors(), &read)[0].outcome, CheckOutcome::Pass);
        }

        // One above: the newest are kept, so where the run is stays right, and the rest is a gap.
        run(3, "tests.long", 2_001, Last::Asleep).await;
        let read = detail(3).await;
        assert_eq!(read.entries.len(), 2_000);
        assert_eq!(read.entries[0].id, "step:entry 1");
        assert_eq!(
            (read.entries[0].index, read.entries[1_999].index),
            (1, 2_000)
        );
        assert_eq!(read.run.activity, Activity::Sleeping);
        assert_eq!(
            read.run.current_entry.as_value().unwrap().id,
            "sleep:entry 2000"
        );
        assert_eq!(read.facts.evidence.completeness, Completeness::Partial);
        assert_eq!(read.facts.evidence.gaps[0].kind, GapKind::ReadLimit);
        let journal = bound(&read.facts.evidence.bounds, "journal");
        assert_eq!((journal.returned, journal.limit), (2_000, Some(2_000)));
        assert_eq!(journal.total, Known::value(2_001));
        assert_eq!(check(&read, "journal-limit"), Some(CheckOutcome::Blocked));
        assert_eq!(
            check(&read, "runtime-agreement"),
            Some(CheckOutcome::Blocked)
        );
        let unread = &read.graph.nodes[1];
        assert_eq!(
            (unread.id.as_str(), unread.label.as_str()),
            ("run:unread", "1 earlier entry wasn't read")
        );
        assert!(
            read.graph
                .frontier
                .label
                .contains("newest 2000 of the run's 2001")
        );
        assert!(
            read.timeline
                .iter()
                .any(|event| event.kind == TimelineKind::Gap && event.entry_id.is_none())
        );

        // Neither a pass nor a failure is known on a journal with entries missing.
        run(4, "tests.long", 2_001, Last::Failed).await;
        for check in evaluate(&behaviors(), &detail(4).await)
            .into_iter()
            .chain(evaluate(&behaviors(), &read))
        {
            assert_eq!(check.outcome, CheckOutcome::Blocked, "{}", check.detail);
        }
        assert!(
            detail(4)
                .await
                .graph
                .nodes
                .last()
                .unwrap()
                .label
                .contains("wasn't read")
        );

        // A pending entry that wasn't read may be what the run waits for, so Spinto doesn't say.
        run(5, "tests.long", 2_001, Last::Completed).await;
        db::table("workflow_runs")
            .filter(db::col("id").eq(id(5)))
            .update(values! { status: "waiting", finished_at: None::<Timestamp> })
            .await
            .unwrap();
        db::table("workflow_steps")
            .filter(db::col("run_id").eq(id(5)) & db::col("name").eq("entry 0"))
            .update(values! { kind: "wait", status: "pending", finished_at: None::<Timestamp> })
            .await
            .unwrap();
        let read = detail(5).await;
        assert_eq!(read.run.activity, Activity::Unknown);
        assert!(matches!(read.run.current_entry, Known::Unknown { .. }));
        assert!(matches!(read.run.tries, Known::Unknown { .. }));
    })
    .await;
}

#[laravel::test]
async fn the_rest_of_a_long_journal_is_a_page_away() {
    let (_database, app) = app("pages").await;
    app.scope(async || {
        run(1, "tests.long", 5_000, Last::Completed).await;
        let read = detail(1).await;
        let mut seen: Vec<u32> = read.entries.iter().rev().map(|entry| entry.index).collect();
        let mut cursor = bound(&read.facts.evidence.bounds, "journal")
            .next_cursor
            .clone();
        while let Some(next) = cursor {
            let page = Reader::new()
                .journal(&id(1), Some(&next), Some(100))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(page.total, Known::value(5_000));
            seen.extend(page.items.iter().map(|entry| entry.index));
            cursor = page.next_cursor;
        }
        assert_eq!(seen, (0..5_000).rev().collect::<Vec<u32>>());
        assert!(
            Reader::new()
                .journal(&id(9), None, None)
                .await
                .unwrap()
                .is_none()
        );

        // 100,000 entries: bounded work, and the same facts.
        run(2, "tests.long", 100_000, Last::Asleep).await;
        let started = Instant::now();
        let read = detail(2).await;
        println!(
            "100,000 entries: the run detail took {:?}",
            started.elapsed()
        );
        // A report reads as of one time, and its snapshot still says how long the reads took.
        let report = Reader::at(ago(0)).run(&id(2)).await.unwrap().unwrap();
        let snapshot = report.facts.snapshot;
        assert!(snapshot.read_finished_at > snapshot.read_started_at);
        assert_eq!(read.entries.len(), 2_000);
        assert_eq!(read.entries[1_999].index, 99_999);
        assert_eq!(read.run.activity, Activity::Sleeping);
        assert_eq!(read.facts.evidence.completeness, Completeness::Partial);
        let page = Reader::new().runs(&RunFilters::default()).await.unwrap();
        assert!(matches!(page.items[0].current_entry, Known::Unknown { .. }));
        assert_eq!(page.items[0].activity, Activity::Unknown);
        assert_eq!(
            page.items[0].last_activity_at, read.run.last_activity_at,
            "the list counts the whole journal's times"
        );
        assert_eq!(page.items[1].current_entry.as_value().unwrap().index, 4_999);
    })
    .await;
}

#[laravel::test]
async fn a_page_reads_whole_journals_or_says_which_it_left_out() {
    let (_database, app) = app("budget").await;
    app.scope(async || {
        // 20 runs of 1,000 entries are exactly the page's 20,000.
        for n in 0..20 {
            run(n, "tests.long", 1_000, Last::Asleep).await;
        }
        let page = Reader::new().runs(&RunFilters::default()).await.unwrap();
        assert!(page.bounds.is_empty(), "{:?}", page.bounds);
        assert!(
            page.items
                .iter()
                .all(|run| run.activity == Activity::Sleeping)
        );

        // One more entry, then a journal longer than the whole budget: only it is left out, and the
        // runs around it keep theirs.
        run(20, "tests.long", 1, Last::Asleep).await;
        let page = Reader::new().runs(&RunFilters::default()).await.unwrap();
        let unknown: Vec<&str> = page
            .items
            .iter()
            .filter(|run| run.activity == Activity::Unknown)
            .map(|run| run.id.as_str())
            .collect();
        assert_eq!(unknown.len(), 1);
        let entries = bound(&page.bounds, "pageEntries");
        assert_eq!(entries.completeness, Completeness::Partial);
        assert!(
            entries
                .reason
                .as_deref()
                .unwrap()
                .starts_with("1 of the runs")
        );

        run(21, "tests.long", 20_001, Last::Asleep).await;
        let page = Reader::new().runs(&RunFilters::default()).await.unwrap();
        assert_eq!(page.items[0].activity, Activity::Unknown);
        assert_eq!(
            page.items
                .iter()
                .filter(|run| run.activity == Activity::Sleeping)
                .count(),
            20
        );
        for run in &page.items {
            let known = run.current_entry.as_value().is_some();
            assert_eq!(known, run.activity == Activity::Sleeping, "{}", run.id);
        }
    })
    .await;
}

#[laravel::test]
async fn tokens_and_search_say_what_they_left_out() {
    let (_database, app) = app("tokens").await;
    app.scope(async || {
        for (n, rows) in [(1, 1_999), (2, 2_000), (3, 2_001)] {
            run(n, "tests.long", 1, Last::Asleep).await;
            let waits: Vec<_> = (0..rows)
                .map(|index| values! { token: format!("run {n} token {index:04}"), run_id: id(n) })
                .collect();
            let resumes: Vec<_> = (0..rows)
                .map(|index| {
                    values! {
                        run_id: id(n), token: format!("run {n} token {index:04}"), number: 1i64,
                        value: "true", created_at: ago(0),
                    }
                })
                .collect();
            for chunk in waits.chunks(1_000) {
                db::table("workflow_waits")
                    .insert(chunk.to_vec())
                    .await
                    .unwrap();
            }
            for chunk in resumes.chunks(1_000) {
                db::table("workflow_resumes")
                    .insert(chunk.to_vec())
                    .await
                    .unwrap();
            }
            let read = detail(n).await;
            for id in ["waits", "resumes"] {
                let bound = bound(&read.facts.evidence.bounds, id);
                assert_eq!(bound.returned, rows.min(2_000) as u64, "{id}");
                assert_eq!(
                    bound.completeness == Completeness::Complete,
                    rows <= 2_000,
                    "{id}"
                );
                assert_eq!(matches!(bound.total, Known::Value { .. }), rows <= 2_000);
            }
        }

        // Label values: 499, 500, then 501 different ones that contain the search.
        for values in [499, 500, 501] {
            db::table("workflow_attributes").delete().await.unwrap();
            let labels: Vec<_> = (0..values)
                .map(|index| {
                    values! {
                        run_id: id(1), name: format!("label {index}"),
                        value: format!("acme {index:04}"),
                    }
                })
                .collect();
            db::table("workflow_attributes")
                .insert(labels)
                .await
                .unwrap();
            let page = Reader::new()
                .runs(&RunFilters {
                    search: Some("acme".into()),
                    ..RunFilters::default()
                })
                .await
                .unwrap();
            assert_eq!(page.items.len(), 1);
            if values <= 500 {
                assert!(page.bounds.is_empty());
                assert_eq!(page.total, Known::value(1));
            } else {
                assert!(
                    matches!(page.total, Known::Unknown { .. }),
                    "{:?}",
                    page.total
                );
                assert_eq!(
                    bound(&page.bounds, "searchedValues").completeness,
                    Completeness::Partial
                );
            }
        }

        // A table the run detail can do without is a gap when it can't be read, never an empty list.
        db::default_connection()
            .unwrap()
            .transaction(async |tx: &mut db::AnyTransaction<'_>| {
                tx.schema().drop("workflow_waits").await
            })
            .await
            .unwrap();
        let read = detail(1).await;
        let gap = &read.facts.evidence.gaps[0];
        assert_eq!(gap.kind, GapKind::Unreadable);
        assert!(gap.detail.contains("`workflow_waits`"), "{}", gap.detail);
        assert!(!gap.detail.contains("no such table"), "{}", gap.detail);
        assert_eq!(read.facts.evidence.completeness, Completeness::Unknown);
        assert_eq!(
            evaluate(&behaviors(), &read)[0].outcome,
            CheckOutcome::Blocked
        );
    })
    .await;
}

#[laravel::test]
async fn groups_and_samples_say_what_they_left_out() {
    let (_database, app) = app("groups").await;
    app.scope(async || {
        let insert = |from: u32, to: u32, workflow: fn(u32) -> String, status: &'static str| async move {
            let rows: Vec<_> = (from..to)
                .map(|n| {
                    values! {
                        id: id(n), workflow: workflow(n), input: "{}", context: "{}",
                        connection: "database", queue: "default", status: status,
                        created_at: ago(1_000), finished_at: (status == "completed").then(|| ago(0)),
                        purge_data: false,
                    }
                })
                .collect();
            for chunk in rows.chunks(1_000) {
                db::table("workflow_runs").insert(chunk.to_vec()).await.unwrap();
            }
        };
        let overview = async || Reader::new().overview("24h").await.unwrap();
        let has = |bounds: &[ReadBound], id: &str| bounds.iter().any(|bound| bound.id == id);
        let name = |n: u32| format!("tests.workflow {n:05}");

        insert(0, 499, name, "completed").await;
        assert!(Reader::new().bounded_definitions().await.unwrap().1.is_empty());
        insert(499, 500, name, "completed").await;
        assert!(Reader::new().bounded_definitions().await.unwrap().1.is_empty());
        insert(500, 501, name, "completed").await;
        let (definitions, bounds) = Reader::new().bounded_definitions().await.unwrap();
        assert_eq!(definitions.len(), 500);
        assert!(definitions.iter().all(|one| one.by_status["completed"] == 1));
        assert!(has(&bounds, "workflows"));

        insert(501, 1_000, name, "completed").await;
        let read = overview().await;
        assert!(!has(&read.bounds, "workflows"), "{:?}", read.bounds);
        assert_eq!(read.workflows.len(), 1_000);
        insert(1_000, 1_001, name, "completed").await;
        let read = overview().await;
        assert_eq!(bound(&read.bounds, "workflows").returned, 1_000);
        assert_eq!(read.created_by_status["completed"], 1_001);

        let one = |_: u32| "tests.many".to_owned();
        insert(1_001, 10_000, one, "completed").await;
        let total = async || Reader::new().runs(&RunFilters::default()).await.unwrap().total;
        assert!(!has(&overview().await.bounds, "durations"));
        assert_eq!(total().await, Known::value(10_000));
        insert(10_000, 10_001, one, "completed").await;
        let read = overview().await;
        assert!(has(&read.bounds, "durations"));
        assert!(matches!(total().await, Known::Unknown { .. }));
        assert_eq!(read.durations.count, 10_000);

        insert(20_000, 25_000, one, "waiting").await;
        assert!(!has(&overview().await.bounds, "waitingRuns"));
        insert(25_000, 25_001, one, "waiting").await;
        let read = overview().await;
        assert_eq!(bound(&read.bounds, "waitingRuns").total, Known::value(5_001));

        // The entries of the newest waiting run: 20,000 of them, which is all a read of several runs
        // reaches, then one more.
        let pend = async |from: usize, to: usize| {
            let rows: Vec<_> = (from..to)
                .map(|index| {
                    values! {
                        run_id: id(25_000), kind: "sleep", name: format!("nap {index}"),
                        status: "pending", tries: 0i64, started_at: ago(500), wake_at: ago(-60_000),
                    }
                })
                .collect();
            for chunk in rows.chunks(1_000) {
                db::table("workflow_steps").insert(chunk.to_vec()).await.unwrap();
            }
        };
        pend(0, 20_000).await;
        assert!(!has(&overview().await.bounds, "waitingEntries"));
        assert!(!has(&Reader::new().bounded_definitions().await.unwrap().1, "workflowEntries"));
        pend(20_000, 20_001).await;
        let read = overview().await;
        assert!(has(&read.bounds, "waitingEntries"), "{:?}", read.bounds);
        assert!(has(&Reader::new().bounded_definitions().await.unwrap().1, "workflowEntries"));
    })
    .await;
}

#[laravel::test]
async fn a_batch_lists_members_up_to_its_limit_and_counts_them_all() {
    let (_database, app) = app("members").await;
    app.scope(async || {
        let connection = db::default_connection().unwrap();
        connection.transaction(queue_tables::migrate).await.unwrap();
        for (batch, members) in [(1, 999), (2, 1_000), (3, 1_001)] {
            db::table("job_batches")
                .insert(values! {
                    id: id(batch), total_jobs: members, pending_jobs: members, failed_jobs: 0,
                    options: "{}", created_at: ago(0),
                })
                .await
                .unwrap();
            let rows: Vec<_> = (0..members)
                .map(|n| values! { batch_id: id(batch), job_id: id(n as u32), status: "pending" })
                .collect();
            for chunk in rows.chunks(500) {
                db::table("job_batch_jobs")
                    .insert(chunk.to_vec())
                    .await
                    .unwrap();
            }
            let read = Queues::new().batch(&id(batch)).await.unwrap().unwrap();
            let limit = read
                .evidence
                .iter()
                .find(|check| check.id == "member-limit");
            assert_eq!(read.members.len(), members.min(1_000) as usize);
            assert_eq!(read.members_by_status["pending"], members as u64);
            assert_eq!(limit.is_some(), members > 1_000);
        }
    })
    .await;
}

fn observed(
    kind: &str,
    subject: &str,
    attempt: i64,
    at: Timestamp,
    outcome: &str,
) -> ObservationRow {
    ObservationRow {
        kind: kind.into(),
        subject: subject.into(),
        part: String::new(),
        attempt,
        at,
        job: None,
        job_attempt: None,
        name: "send.invoice".into(),
        outcome: Some(outcome.into()),
        duration_ms: Some(5),
        error_line: (kind == "job-failed").then(|| "the card was declined".into()),
        queue: Some("default".into()),
        trace_id: None,
    }
}

/// One test, because the observation buffer is one per process.
#[laravel::test]
async fn observations_past_a_limit_are_never_called_a_pass() {
    let (database, app) = app("observations").await;
    app.scope(async || {
        run(1, "tests.long", 1, Last::Completed).await;
        run(2, "tests.long", 1, Last::Completed).await;

        // A job that failed for good, was put back by `queue:retry`, and failed again. It advanced
        // the run both times.
        for (back, error_back) in [(30_000, 31_000), (10_000, 11_000)] {
            record(observed(
                "job-attempt",
                "database:9",
                1,
                ago(back),
                "failed",
            ));
            record(observed(
                "job-failed",
                "database:9",
                1,
                ago(error_back),
                "failed",
            ));
            record(ObservationRow {
                job: Some("database:9".into()),
                job_attempt: Some(1),
                name: "tests.long".into(),
                ..observed("advance", &id(1), 0, ago(error_back + 500), "failed")
            });
        }
        // Attempts whose errors Spinto never had, or doesn't record.
        record(observed(
            "job-attempt",
            "database:10",
            1,
            ago(5_000),
            "failed",
        ));
        record(observed(
            "job-attempt",
            "database:11",
            1,
            ago(4_000),
            "retrying",
        ));
        record(observed(
            "job-attempt",
            "database:12",
            1,
            ago(3_000),
            "succeeded",
        ));
        flush().await;

        let reader = Reader::new();
        let listed = reader
            .job_attempts(&JobFilters::default())
            .await
            .unwrap()
            .items;
        let error = |job: &str| {
            listed
                .iter()
                .filter(|attempt| attempt.job == job)
                .map(|attempt| attempt.error.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(error("database:9").len(), 2);
        assert!(error("database:9").iter().all(|error| {
            error
                .as_value()
                .is_some_and(|error| error.first_line == "the card was declined")
        }));
        assert!(matches!(error("database:10")[0], Known::Unknown { .. }));
        assert!(matches!(error("database:11")[0], Known::Unsupported { .. }));
        assert_eq!(error("database:12"), [Known::None]);

        let tree = reader.attempt_tree(&id(1)).await.unwrap().unwrap();
        assert_eq!(tree.job_attempts.len(), 2, "both attempts numbered 1");
        assert_eq!(tree.links.len(), 2);
        assert!(tree.job_attempts.iter().all(|attempt| {
            attempt.attempt.as_value().unwrap().runs == [id(1)] && attempt.advances.len() == 1
        }));
        let history = reader.job("database:9").await.unwrap().unwrap();
        assert_eq!(
            history
                .attempts
                .iter()
                .map(|one| one.attempt)
                .collect::<Vec<_>>(),
            [1, 1]
        );

        // 4,999 and 5,000 observations of a run, then one more.
        let more = async |from: i64, to: i64| {
            for n in from..to {
                record(ObservationRow {
                    part: format!("step:s{n}"),
                    name: "tests.long".into(),
                    ..observed("step-try", &id(2), 1, ago(10_000 - n), "succeeded")
                });
                if n % 2_000 == 0 {
                    flush().await;
                }
            }
            flush().await;
            detail(2).await
        };
        for (from, to) in [(0, 4_999), (4_999, 5_000)] {
            let read = more(from, to).await;
            assert_eq!(check(&read, "observations"), Some(CheckOutcome::Pass));
            let bound = bound(&read.facts.evidence.bounds, "observations");
            assert_eq!(bound.completeness, Completeness::Complete);
            assert_eq!(bound.returned, to as u64);
        }
        let read = more(5_000, 5_001).await;
        assert_eq!(check(&read, "observations"), Some(CheckOutcome::Blocked));
        assert_eq!(read.facts.evidence.completeness, Completeness::Partial);
        assert_eq!(read.facts.observation.completeness, Completeness::Partial);
        assert_eq!(
            read.facts.observation.availability,
            ObservationAvailability::Available
        );
        assert!(matches!(
            read.facts.observation.known_lost,
            Known::Unknown { .. }
        ));
        let newest: BTreeSet<&str> = read
            .timeline
            .iter()
            .filter_map(|event| event.entry_id.as_deref())
            .collect();
        assert!(newest.contains("step:s5000") && !newest.contains("step:s0"));
        let tree = Reader::new().attempt_tree(&id(2)).await.unwrap().unwrap();
        assert!(
            tree.gaps[0].contains("Older ones weren't read"),
            "{:?}",
            tree.gaps
        );

        // Throughput by job name: 1,000 groups, then 1,001. The totals count every attempt.
        let names = async |from: i64, to: i64| {
            for n in from..to {
                record(ObservationRow {
                    name: format!("job {n:04}"),
                    ..observed(
                        "job-attempt",
                        &format!("database:n{n}"),
                        1,
                        ago(1_000),
                        "succeeded",
                    )
                });
            }
            flush().await;
            Reader::new().job_throughput("1h").await.unwrap()
        };
        // Three groups are there already, from above.
        assert!(names(0, 997).await.bounds.is_empty());
        let cut = names(997, 998).await;
        assert_eq!(bound(&cut.bounds, "jobNames").limit, Some(1_000));
        assert_eq!(cut.attempts, 998 + 5);

        // Workers: 500 check-ins, then 501.
        for (from, to, whole) in [(0, 500, true), (500, 501, false)] {
            let rows: Vec<_> = (from..to)
                .map(|pid: i64| {
                    values! {
                        host: "test", pid: pid, started_at: ago(9_000), connection: "database",
                        queues: "[\"default\"]", last_seen_at: ago(1_000),
                    }
                })
                .collect();
            db::table("spinto_worker_sightings")
                .insert(rows)
                .await
                .unwrap();
            let workers = Reader::new().workers().await.unwrap();
            assert_eq!(workers.workers.len(), 500);
            assert_eq!(workers.bounds.is_empty(), whole);
        }

        // The observations of the jobs that advanced a run: 5,000, then one more.
        run(3, "tests.long", 1, Last::Completed).await;
        record(ObservationRow {
            job: Some("database:20".into()),
            job_attempt: Some(1),
            ..observed("advance", &id(3), 0, ago(9_000), "completed")
        });
        for (from, to, whole) in [(0, 5_000, true), (5_000, 5_001, false)] {
            for n in from..to {
                record(observed(
                    "job-attempt",
                    "database:20",
                    n + 1,
                    ago(8_000 - n),
                    "released",
                ));
            }
            flush().await;
            let tree = Reader::new().attempt_tree(&id(3)).await.unwrap().unwrap();
            let cut = tree
                .gaps
                .iter()
                .any(|gap| gap.contains("Older ones weren't read"));
            assert_eq!(cut, !whole, "{:?}", tree.gaps);
        }
    })
    .await;

    // Through a connection that can't send the attempts' times back, there is no next page, and the
    // agent reads which setting to change.
    #[cfg(feature = "mcp")]
    {
        let coarse = connect(&database.0, 0);
        let (text, answer) = tool(&coarse, "list_job_history", json!({ "limit": 10 })).await;
        assert!(text.contains("DB_TIME_PRECISION"), "{text}");
        assert!(text.contains("Not complete"), "{text}");
        let page = &answer["result"]["page"];
        assert_eq!(page["items"].as_array().unwrap().len(), 10, "{answer}");
        assert_eq!(page["nextCursor"], Value::Null);
        assert_eq!(page["bounds"][0]["id"], "jobAttempts");
    }
    drop(database);
}

/// One MCP tool call over HTTP: the text an agent reads, and the structured answer.
#[cfg(feature = "mcp")]
async fn tool(app: &Application, name: &str, arguments: Value) -> (String, Value) {
    let body = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": name, "arguments": arguments, "_meta": {
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientInfo": { "name": "spinto-tests", "version": "0" },
            "io.modelcontextprotocol/clientCapabilities": {},
        } },
    });
    let answer: Value = app
        .post("/spinto/mcp")
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("mcp-protocol-version", "2026-07-28")
        .header("mcp-method", "tools/call")
        .header("mcp-name", name)
        .body(body.to_string())
        .await
        .json();
    let result = &answer["result"];
    assert_ne!(result["isError"], true, "{answer}");

    (
        result["content"][0]["text"].as_str().unwrap().to_owned(),
        result["structuredContent"].clone(),
    )
}

/// An agent gets the same limits as the pages, in the text and in the record.
#[cfg(feature = "mcp")]
#[laravel::test]
async fn agents_read_the_same_limits() {
    let (_database, app) = app("agents").await;
    app.scope(async || run(1, "tests.long", 2_150, Last::Completed).await)
        .await;

    let (text, answer) = tool(&app, "inspect_workflow_run", json!({ "run_id": id(1) })).await;
    assert!(text.contains("- execution: completed"), "{text}");
    assert!(text.contains("- evidence: partial"), "{text}");
    assert!(text.contains("150 earlier entries weren't read"), "{text}");
    let facts = &answer["result"]["facts"];
    assert_eq!(facts["evidence"]["completeness"], "partial");
    assert_eq!(facts["behavior"]["outcome"], "notRun");
    let journal = facts["evidence"]["bounds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|bound| bound["id"] == "journal")
        .unwrap();
    let mut cursor = journal["nextCursor"].clone();
    assert!(text.contains(cursor.as_str().unwrap()), "{text}");

    // The cursor reads the earlier entries, newest first, and ends.
    let mut earlier = Vec::new();
    while cursor.is_string() {
        let (_, answer) = tool(
            &app,
            "inspect_workflow_run",
            json!({ "run_id": id(1), "journal_cursor": cursor }),
        )
        .await;
        let page = &answer["result"]["journal"];
        for entry in page["items"].as_array().unwrap() {
            earlier.push(entry["index"].as_u64().unwrap());
        }
        cursor = page["nextCursor"].clone();
    }
    assert_eq!(earlier, (0..150).rev().collect::<Vec<u64>>());

    // An entry that wasn't read isn't called absent, and one that was reads as before.
    let step = |entry: &str| json!({ "run_id": id(1), "entry_id": entry });
    let (text, answer) = tool(&app, "inspect_workflow_step", step("step:entry 3")).await;
    assert_eq!(answer["result"]["unread"], 150, "{answer}");
    assert!(text.contains("may be"), "{text}");
    let (_, answer) = tool(&app, "inspect_workflow_step", step("step:entry 2149")).await;
    assert_eq!(answer["result"]["entry"]["index"], 2_149, "{answer}");

    // The search read part of the journal, so it doesn't claim to have covered the store.
    let (text, answer) = tool(&app, "search_workflows", json!({ "query": "entry 3" })).await;
    assert_eq!(answer["result"]["complete"], false);
    assert_eq!(answer["result"]["bounds"][0]["id"], "journal", "{answer}");
    assert!(text.contains("Not complete"), "{text}");

    // A list whose limit cut nothing says nothing.
    let (text, answer) = tool(&app, "list_workflow_runs", json!({})).await;
    assert_eq!(answer["result"].get("bounds"), None);
    assert!(!text.contains("Not complete"), "{text}");
}
