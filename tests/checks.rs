//! `checks::evaluate` over run details the reader wrote from real runs. Pure: no store, no clock,
//! no container. The fixtures prove how results read, never what the runtime does.

use spinto::checks::{Behavior, Verdict, evaluate};
use spinto::contracts::checks::EXPECTATION_PREFIX;
use spinto::contracts::{CheckOutcome, Known, RunDetail, RunStatus, Source};

fn completed() -> RunDetail {
    serde_json::from_str(include_str!("fixtures/run-detail.completed.json")).expect("a run detail")
}

/// A behavior that reads one entry's recorded duration and nothing else.
fn quick(entry_id: &'static str, limit_ms: i64) -> impl Fn(&RunDetail) -> Verdict {
    move |run| {
        let expected = format!("at most {limit_ms} ms");
        let Some(entry) = run.entries.iter().find(|entry| entry.id == entry_id) else {
            return Verdict::new(CheckOutcome::NotRun, expected, Known::NotYet);
        };
        match &entry.duration_ms {
            Known::Value { value } => {
                let outcome = if *value <= limit_ms {
                    CheckOutcome::Pass
                } else {
                    CheckOutcome::Fail
                };
                Verdict::new(outcome, expected, Known::value(format!("{value} ms"))).compared(entry)
            }
            _ => Verdict::new(CheckOutcome::NotRun, expected, Known::NotYet).compared(entry),
        }
    }
}

#[test]
fn only_the_runs_own_workflow_is_checked_in_declaration_order() {
    let run = completed();
    let behaviors = [
        Behavior::new(
            "customers.onboard",
            "welcome pack within 1 s",
            quick("step:build welcome pack", 1_000),
        ),
        Behavior::new("invoices.send", "never applies", |_: &RunDetail| {
            panic!("a behavior of another workflow ran")
        }),
        Behavior::new(
            "customers.onboard",
            "email within 1 s",
            quick("step:send welcome email", 1_000),
        ),
    ];

    let checks = evaluate(&behaviors, &run);

    let ids: Vec<&str> = checks.iter().map(|check| check.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "expectation:welcome pack within 1 s",
            "expectation:email within 1 s"
        ]
    );
    assert!(
        checks.iter().all(
            |check| check.id.starts_with(EXPECTATION_PREFIX) && check.source == Source::Derived
        )
    );
    assert!(
        run.evidence
            .iter()
            .all(|check| !check.id.starts_with(EXPECTATION_PREFIX)),
        "Spinto's own checks never use the prefix"
    );
    assert_eq!(checks[0].label, "welcome pack within 1 s");
    assert_eq!(checks[0].outcome, CheckOutcome::Fail);
    assert_eq!(checks[1].outcome, CheckOutcome::Pass);
}

#[test]
fn a_result_names_the_expected_and_observed_values_and_the_record_it_compared() {
    let run = completed();
    let behaviors = [Behavior::new(
        "customers.onboard",
        "welcome pack within 1 s",
        quick("step:build welcome pack", 1_000),
    )];

    let checks = evaluate(&behaviors, &run);

    assert_eq!(
        checks[0].detail,
        format!(
            "Expected at most 1000 ms; observed 3002 ms. Compared step:build welcome pack (workflow_steps: run_id={}, kind=step, name=build welcome pack).",
            run.run.id
        )
    );
}

#[test]
fn a_value_the_run_doesnt_show_says_why() {
    let run = completed();
    let unrecorded = |run: &RunDetail| {
        Verdict::new(
            CheckOutcome::Blocked,
            "1 try",
            Known::unsupported("the runtime doesn't count a try a stopped worker cut short"),
        )
        .compared(&run.run)
    };
    let unreached = |_: &RunDetail| Verdict::new(CheckOutcome::NotRun, "a refund", Known::NotYet);
    let behaviors = [
        Behavior::new("customers.onboard", "unrecorded", unrecorded),
        Behavior::new("customers.onboard", "unreached", unreached),
    ];

    let checks = evaluate(&behaviors, &run);

    assert_eq!(
        checks[0].detail,
        format!(
            "Expected 1 try; not recorded: the runtime doesn't count a try a stopped worker cut short. Compared the run (workflow_runs: id={}).",
            run.run.id
        )
    );
    assert_eq!(checks[0].outcome, CheckOutcome::Blocked);
    assert_eq!(
        checks[1].detail,
        "Expected a refund; the run hasn't got that far."
    );
    assert_eq!(checks[1].outcome, CheckOutcome::NotRun);
}

/// C8: the evaluator never reads the run's status, and adding its checks leaves the status alone.
#[test]
fn a_check_and_the_runs_status_never_change_each_other() {
    let behaviors = [Behavior::new(
        "customers.onboard",
        "welcome pack within 1 s",
        quick("step:build welcome pack", 1_000),
    )];
    let mut run = completed();

    let as_completed = evaluate(&behaviors, &run);
    run.evidence.extend(as_completed.clone());
    assert_eq!(as_completed[0].outcome, CheckOutcome::Fail);
    assert_eq!(run.run.status, RunStatus::Completed, "a failing check");

    for status in [RunStatus::Failed, RunStatus::Cancelled, RunStatus::Running] {
        run.run.status = status;
        assert_eq!(evaluate(&behaviors, &run), as_completed, "{status:?}");
    }
}

/// The fixtures the run page's expected behaviors are designed from: a real run's page detail, and
/// that run with an interrupted try added by hand. Both must still match the contracts exactly.
#[test]
fn the_checks_fixtures_round_trip() {
    for text in [
        include_str!("fixtures/checks.completed.json"),
        include_str!("fixtures/checks.interrupted.json"),
    ] {
        let json: serde_json::Value = serde_json::from_str(text).expect("JSON");
        let detail: RunDetail = serde_json::from_value(json.clone()).expect("a run detail");
        assert_eq!(serde_json::to_value(&detail).expect("serializes"), json);
        assert!(
            detail
                .evidence
                .iter()
                .any(|check| check.id.starts_with(EXPECTATION_PREFIX)),
            "{} has expected behaviors",
            detail.run.id
        );
    }
}
