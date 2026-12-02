//! The observation fixtures are records the reader wrote from a real run whose worker was killed
//! mid-step (see `tests/observations_postgres.rs`). Each must still deserialize into the Rust
//! contracts and serialize back unchanged. They prove the records' shape, not the observer.

use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use spinto::contracts::observations::{
    AttemptTree, JobAttempt, JobHistory, JobThroughput, WorkerLiveness, Workers,
};
use spinto::contracts::{AttemptOutcome, CheckOutcome, Known, Paginated, RunDetail, Source};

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

#[test]
fn the_killed_worker_run_round_trips() {
    let run: RunDetail = load("observations.run.json");
    let pack = run
        .entries
        .iter()
        .find(|entry| entry.id == "step:build welcome pack")
        .unwrap();
    let outcomes: Vec<_> = pack
        .attempts
        .iter()
        .map(|attempt| attempt.outcome)
        .collect();
    assert_eq!(
        outcomes,
        [AttemptOutcome::Interrupted, AttemptOutcome::Succeeded]
    );
    assert!(
        pack.attempts
            .iter()
            .all(|attempt| attempt.source == Source::Observation)
    );
    let observed = run
        .evidence
        .iter()
        .find(|check| check.id == "observations")
        .unwrap();
    assert_eq!(observed.outcome, CheckOutcome::Pass);
}

#[test]
fn observation_records_round_trip() {
    let tree: AttemptTree = load("observations.attempt-tree.json");
    assert!(tree.job_attempts.iter().any(|group| {
        group.advances.iter().any(|advance| {
            advance
                .tries
                .iter()
                .any(|step| step.outcome == Known::value(AttemptOutcome::Interrupted))
        })
    }));

    let job: JobHistory = load("observations.job.json");
    assert_eq!(job.attempts.len(), 2);
    assert!(matches!(job.attempts[0].outcome, Known::Unknown { .. }));

    let workers: Workers = load("observations.workers.json");
    assert!(
        workers
            .workers
            .iter()
            .any(|worker| worker.liveness == WorkerLiveness::NotSeen)
    );
    assert!(
        workers
            .workers
            .iter()
            .all(|worker| worker.host == "worker-host")
    );

    let page: Paginated<JobAttempt> = load("observations.job-attempts.json");
    assert!(!page.items.is_empty());
    let throughput: JobThroughput = load("observations.throughput.json");
    assert_eq!(throughput.attempts, page.items.len() as u64);
}
