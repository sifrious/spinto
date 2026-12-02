//! The queue fixtures are `spinto.v1` records the queue reader wrote from rows a real worker left
//! (see `tests/queues_postgres.rs`). Each one must still deserialize into the Rust contracts and
//! serialize back unchanged.
//!
//! These tests prove the fixtures' shape only. Whether the reader agrees with the runtime is
//! `queues_postgres`'s job.

use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use spinto::contracts::queues::{
    BatchDetail, BatchState, BatchSummary, FailedJobs, MemberStatus, QueueDepth, SizeAccuracy,
};
use spinto::contracts::{CheckOutcome, Known, Paginated, Source};

fn load<T: DeserializeOwned + Serialize>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let json: Value = serde_json::from_str(&text).expect("the fixture is JSON");
    let value: T = serde_json::from_value(json.clone())
        .unwrap_or_else(|error| panic!("{name} doesn't match the contracts: {error}"));
    assert_eq!(
        serde_json::to_value(&value).unwrap(),
        json,
        "{name} changes when it round-trips"
    );
    for hidden in [
        "hidden_context",
        "import_signing_secret",
        "hidden-import-value",
    ] {
        assert!(!text.contains(hidden), "{name} shows `{hidden}`");
    }

    value
}

#[test]
fn the_depth_fixture_is_an_exact_mid_batch_count() {
    let depths: Vec<QueueDepth> = load("queues.depths.json");
    let depth = &depths[0];

    assert_eq!(depth.accuracy, Known::value(SizeAccuracy::Exact));
    assert_eq!(depth.reserved, Known::value(1));
    assert_eq!(depth.provenance.source, Source::RuntimeApi);
}

#[test]
fn the_failed_jobs_fixture_lists_the_failed_part_with_its_commands() {
    let failed: FailedJobs = load("queues.failed-jobs.json");
    let Known::Value { value: page } = &failed.page else {
        panic!("the failed jobs are listed");
    };
    let job = &page.items[0];

    assert_eq!(page.total, Known::value(1));
    assert!(job.error.first_line.contains("isn't an email address"));
    assert!(matches!(job.payload, Known::Value { .. }));
    assert!(matches!(job.batch_id, Known::Value { .. }));
    assert_eq!(job.provenance.table.as_deref(), Some("failed_jobs"));
    assert!(
        job.actions
            .iter()
            .all(|action| !action.enabled && action.cli_equivalent.is_some())
    );
    assert!(matches!(failed.cloud, Known::Unsupported { .. }));
}

#[test]
fn the_batch_fixtures_cover_a_running_and_a_finished_batch() {
    let running: BatchDetail = load("queues.batch.in-progress.json");
    let finished: BatchDetail = load("queues.batch.finished.json");
    let listed: Paginated<BatchSummary> = load("queues.batches.json");

    assert_eq!(running.batch.state, BatchState::InProgress);
    assert!(
        running
            .members
            .iter()
            .any(|member| member.status == MemberStatus::Pending)
    );
    assert_eq!(finished.batch.state, BatchState::Finished);
    assert_eq!(finished.batch.failed_jobs, 1);
    for detail in [&running, &finished] {
        assert!(
            detail
                .evidence
                .iter()
                .all(|check| check.outcome == CheckOutcome::Pass)
        );
    }
    assert_eq!(listed.items[0].id, finished.batch.id);
}
