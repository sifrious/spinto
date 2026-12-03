//! The onboarding example's expected behaviors over run details the reader wrote from real runs.
//! Pure: no store, no worker. Fixtures prove how a result reads, never what the runtime does.
//!
//! `checks.completed.json` is the run page's `detail` for a real `demo:start --pack-seconds 20`
//! run, advanced by a worker with `SPINTO_ENABLED=false`, so Spinto observed none of its tries.
//! `checks.interrupted.json` is that run with a try cut short by a stopped worker added to
//! `build welcome pack` by hand, the way Spinto's observer records one; its entry's provenance says
//! `fixture`. `SPINTO_WRITE_FIXTURES=1 cargo test --test checks` rewrites it.

use std::path::Path;

use app::checks::{behaviors, welcome_pack_builds_once, welcome_pack_is_quick};
use spinto::checks::evaluate;
use spinto::contracts::checks::EXPECTATION_PREFIX;
use spinto::contracts::{Attempt, AttemptOutcome, CheckOutcome, EvidenceCheck, Known, RunDetail, RunStatus, Source};

const WELCOME_PACK: &str = "step:build welcome pack";

fn fixture(name: &str) -> RunDetail {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));

    serde_json::from_str(&text).expect("a run detail")
}

fn expectations(run: &RunDetail) -> Vec<EvidenceCheck> {
    run.evidence
        .iter()
        .filter(|check| check.id.starts_with(EXPECTATION_PREFIX))
        .cloned()
        .collect()
}

fn welcome_pack(run: &mut RunDetail) -> &mut spinto::contracts::Entry {
    run.entries
        .iter_mut()
        .find(|entry| entry.id == WELCOME_PACK)
        .expect("the run built the welcome pack")
}

/// The run that completed while its welcome pack took 20 seconds.
#[test]
fn a_completed_run_fails_the_time_bound() {
    let run = fixture("checks.completed.json");
    assert_eq!(run.run.status, RunStatus::Completed);

    let checks = evaluate(&behaviors(), &run);

    assert_eq!(checks, expectations(&run), "the page showed what the function computes");
    assert_eq!(checks[0].label, "build welcome pack finishes within 10 s");
    assert_eq!(checks[0].outcome, CheckOutcome::Fail);
    assert!(
        checks[0].detail.starts_with(
            "Expected at most 10 s; observed 20.0 s. Compared step:build welcome pack (workflow_steps: run_id="
        ),
        "{}",
        checks[0].detail
    );
    assert_eq!(
        run.run.status,
        RunStatus::Completed,
        "a failing check leaves the run completed"
    );
}

/// Without Spinto's observer, one counted try can't rule out a try a stopped worker cut short.
#[test]
fn a_try_count_the_observer_didnt_see_is_blocked() {
    let run = fixture("checks.completed.json");

    let verdict = welcome_pack_builds_once(&run);

    assert_eq!(verdict.outcome, CheckOutcome::Blocked);
    assert!(matches!(verdict.observed, Known::Unsupported { .. }));
    assert_eq!(verdict.compared[0].entry_id.as_deref(), Some(WELCOME_PACK));
}

#[test]
fn an_observed_single_try_passes() {
    let mut run = fixture("checks.completed.json");
    welcome_pack(&mut run).attempts[0].source = Source::Observation;

    let verdict = welcome_pack_builds_once(&run);

    assert_eq!(verdict.outcome, CheckOutcome::Pass);
    assert_eq!(verdict.observed, Known::value("1 try".to_owned()));
}

/// The runtime still says one try; the interrupted one makes two.
#[test]
fn an_interrupted_try_fails_exactly_once() {
    let run = fixture("checks.interrupted.json");
    let entry = run
        .entries
        .iter()
        .find(|entry| entry.id == WELCOME_PACK)
        .expect("the entry");
    assert_eq!(entry.tries, 1);
    assert_eq!(entry.provenance.source, Source::Fixture);

    let verdict = welcome_pack_builds_once(&run);

    assert_eq!(verdict.outcome, CheckOutcome::Fail);
    assert_eq!(
        verdict.observed,
        Known::value("2 tries, 1 cut short by a stopped worker".to_owned())
    );
    assert_eq!(evaluate(&behaviors(), &run), expectations(&run));
}

/// A run that hasn't reached the welcome pack has nothing to compare yet.
#[test]
fn a_run_that_hasnt_built_the_welcome_pack_is_not_run() {
    let run = fixture("run-detail.waiting.json");

    for check in evaluate(&behaviors(), &run) {
        assert_eq!(check.outcome, CheckOutcome::NotRun, "{}", check.label);
        assert!(
            check.detail.ends_with("the run hasn't got that far."),
            "{}",
            check.detail
        );
    }
}

/// C8, from the host's side: the behaviors read entries, never the run's status.
#[test]
fn the_runs_status_never_changes_a_result() {
    for name in [
        "checks.completed.json",
        "checks.interrupted.json",
        "run-detail.completed.json",
    ] {
        let mut run = fixture(name);
        let before = (welcome_pack_is_quick(&run), welcome_pack_builds_once(&run));

        for status in [RunStatus::Failed, RunStatus::Cancelled, RunStatus::Waiting] {
            run.run.status = status;
            run.run.status_raw = format!("{status:?}").to_lowercase();
            assert_eq!(
                (welcome_pack_is_quick(&run), welcome_pack_builds_once(&run)),
                before,
                "{name} as {status:?}"
            );
        }
    }
}

/// Writes `checks.interrupted.json` from the real run when `SPINTO_WRITE_FIXTURES=1`.
#[test]
fn the_interrupted_fixture_is_the_real_run_plus_one_interrupted_try() {
    let mut run = fixture("checks.completed.json");
    run.evidence.retain(|check| !check.id.starts_with(EXPECTATION_PREFIX));
    let entry = welcome_pack(&mut run);
    let succeeded = entry.attempts.pop().expect("the counted try");
    entry.attempts = vec![
        Attempt {
            number: 1,
            outcome: AttemptOutcome::Interrupted,
            error: Known::None,
            finished_at: Known::unsupported("its worker stopped before the try ended"),
            started_at: None,
            retry_at: Known::None,
            source: Source::Observation,
        },
        Attempt { number: 2, ..succeeded },
    ];
    entry.provenance.source = Source::Fixture;
    let checks = evaluate(&behaviors(), &run);
    run.evidence.extend(checks);

    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/checks.interrupted.json");
    let json = serde_json::to_string_pretty(&run).expect("serializes");
    if std::env::var("SPINTO_WRITE_FIXTURES").is_ok_and(|value| value == "1") {
        std::fs::write(&path, format!("{json}\n")).expect("the fixture is written");
    }

    let written = std::fs::read_to_string(&path).expect("the fixture exists");
    assert_eq!(written, format!("{json}\n"), "rewrite it with SPINTO_WRITE_FIXTURES=1");
}
