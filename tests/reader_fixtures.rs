//! The JSON fixtures the frontend renders are `spinto.v1` records the reader wrote from real runs
//! (see `tests/reader_postgres.rs`). Each one must still deserialize into the Rust contracts and
//! serialize back unchanged, so a contract change that breaks them fails here first.
//!
//! These tests prove the fixtures' shape only. Whether the reader agrees with the runtime is
//! `reader_postgres` and `reader_sqlite`'s job.

use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use spinto::contracts::evidence::{Completeness, SnapshotConsistency};
use spinto::contracts::{
    Activity, Capabilities, CheckOutcome, Known, Overview, Paginated, RunDetail, RunStatus,
    RunSummary, Source, WorkflowDefinition,
};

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

    value
}

/// Every record read from the store says which table and row it came from.
fn assert_provenance(detail: &RunDetail) {
    let run = &detail.run.provenance;
    assert_eq!(run.source, Source::WorkflowStore);
    assert_eq!(run.table.as_deref(), Some("workflow_runs"));
    assert_eq!(run.key, Some(format!("id={}", detail.run.id)));
    for entry in &detail.entries {
        assert_eq!(entry.provenance.table.as_deref(), Some("workflow_steps"));
        assert!(
            entry
                .provenance
                .key
                .as_deref()
                .is_some_and(|key| key.starts_with("run_id="))
        );
    }
    let agreement = detail
        .evidence
        .iter()
        .find(|check| check.id == "runtime-agreement")
        .expect("a runtime agreement check");
    assert_eq!(agreement.outcome, CheckOutcome::Pass);
    assert_eq!(agreement.source, Source::RuntimeApi);
}

#[test]
fn run_details_round_trip() {
    for name in [
        "run-detail.completed.json",
        "run-detail.waiting.json",
        "run-detail.failed.json",
        "run-detail.retrying.json",
    ] {
        let detail: RunDetail = load(name);
        assert_provenance(&detail);
    }

    let completed: RunDetail = load("run-detail.completed.json");
    assert_eq!(completed.run.status, RunStatus::Completed);
    let waiting: RunDetail = load("run-detail.waiting.json");
    assert_eq!(waiting.run.status, RunStatus::Waiting);
    assert_eq!(waiting.run.finished_at, Known::NotYet);
    let failed: RunDetail = load("run-detail.failed.json");
    assert_eq!(failed.run.status, RunStatus::Failed);
}

/// The fixture of the 0.1.0 release, as it shipped: JSON that was saved then still loads, and what 0.1
/// didn't write is unknown, never a pass.
#[test]
fn a_run_detail_saved_by_0_1_still_loads() {
    let json = include_str!("fixtures/0.1.0/run-detail.completed.json");
    assert!(!json.contains("\"facts\"") && !json.contains("\"endedBy\""));
    let detail: RunDetail = serde_json::from_str(json).expect("the contracts still read 0.1.0");

    assert_eq!(detail.run.status, RunStatus::Completed);
    assert!(detail.entries.iter().all(|entry| {
        entry.timed_out == Some(false) && matches!(entry.ended_by, Known::Unknown { .. })
    }));
    let facts = &detail.facts;
    assert_eq!(facts.execution.status, RunStatus::Unrecognized);
    assert_eq!(facts.execution.activity, Activity::Unknown);
    assert_eq!(facts.evidence.completeness, Completeness::Unknown);
    assert_eq!(facts.observation.completeness, Completeness::Unknown);
    assert_eq!(facts.reconciliation.outcome, CheckOutcome::NotRun);
    assert_eq!(facts.snapshot.consistency, SnapshotConsistency::Unknown);
    assert_eq!(facts.behavior.outcome, CheckOutcome::NotRun);
    for detail in [
        &facts.evidence.gaps[0].detail,
        &facts.observation.detail,
        &facts.reconciliation.detail,
        &facts.snapshot.detail,
        &facts.behavior.detail,
    ] {
        assert!(
            detail.starts_with("Spinto 0.1 wrote this record"),
            "{detail}"
        );
    }
}

#[test]
fn lists_and_overview_round_trip() {
    let page: Paginated<RunSummary> = load("runs.page.json");
    assert!(!page.items.is_empty());
    assert!(
        page.items.windows(2).all(|pair| pair[0].id > pair[1].id),
        "newest first"
    );

    let overview: Overview = load("overview.json");
    assert_eq!(overview.aggregation.len(), 7);

    let definitions: Vec<WorkflowDefinition> = load("workflows.json");
    assert!(
        definitions
            .iter()
            .all(|definition| matches!(definition.registered, Known::Unsupported { .. }))
    );

    let capabilities: Capabilities = load("capabilities.json");
    assert_eq!(capabilities.schema.outcome, CheckOutcome::Pass);
    assert!(capabilities.read_only);
}
