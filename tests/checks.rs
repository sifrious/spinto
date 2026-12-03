//! `checks::evaluate` over run details the reader wrote from real runs. Pure: no store, no clock,
//! no container. The fixtures prove how results read, never what the runtime does.

use spinto::checks::{Behavior, Verdict, declared_workflows, evaluate, results};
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
    let pack = run
        .entries
        .iter()
        .find(|entry| entry.id == "step:build welcome pack");
    let took = pack
        .and_then(|entry| entry.duration_ms.as_value())
        .expect("the pack took some time");
    let behaviors = [Behavior::new(
        "customers.onboard",
        "welcome pack within 1 s",
        quick("step:build welcome pack", 1_000),
    )];

    let checks = evaluate(&behaviors, &run);

    assert_eq!(
        checks[0].detail,
        format!(
            "Expected at most 1000 ms; observed {took} ms. Compared step:build welcome pack (workflow_steps: run_id={}, kind=step, name=build welcome pack).",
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

#[test]
fn declared_workflows_keep_their_first_declaration_order() {
    let behaviors = [
        Behavior::new("customers.onboard", "a", |_: &RunDetail| unreachable!()),
        Behavior::new("invoices.send", "b", |_: &RunDetail| unreachable!()),
        Behavior::new("customers.onboard", "c", |_: &RunDetail| unreachable!()),
    ];

    assert_eq!(
        declared_workflows(&behaviors),
        [
            (
                "customers.onboard".to_owned(),
                vec!["a".to_owned(), "c".to_owned()]
            ),
            ("invoices.send".to_owned(), vec!["b".to_owned()]),
        ]
    );
    assert!(declared_workflows(&[]).is_empty());
}

#[test]
fn results_evaluate_each_run_as_the_run_page_does() {
    let run = completed();
    let mut other = completed();
    other.run.workflow = "invoices.send".into();
    let behaviors = [
        Behavior::new(
            "customers.onboard",
            "welcome pack within 1 s",
            quick("step:build welcome pack", 1_000),
        ),
        Behavior::new(
            "customers.onboard",
            "email within 1 s",
            quick("step:send welcome email", 1_000),
        ),
    ];

    let found = results(&behaviors, "customers.onboard", &[run.clone(), other]);

    assert_eq!(found.workflow, "customers.onboard");
    assert_eq!(
        found.behaviors,
        ["welcome pack within 1 s", "email within 1 s"]
    );
    assert_eq!(found.runs.len(), 1, "a run of another workflow is left out");
    assert_eq!(found.runs[0].run, run.run);
    assert_eq!(found.runs[0].checks, evaluate(&behaviors, &run));
}

/// The verification page's records as the dashboard sent them for the demo data
/// `scripts/demo/launch.sh` leaves. They must still match the contract exactly, and each run's
/// checks line up with the workflow's behaviors.
#[test]
fn the_verification_fixture_round_trips() {
    let json: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/verification.json")).expect("JSON");
    let workflows: Vec<spinto::contracts::checks::WorkflowBehaviors> =
        serde_json::from_value(json.clone()).expect("the verification records");
    assert_eq!(serde_json::to_value(&workflows).expect("serializes"), json);

    for workflow in &workflows {
        assert!(workflow.runs.len() <= 25);
        for run in &workflow.runs {
            assert_eq!(run.run.workflow, workflow.workflow);
            assert!(run.run.status.has_ended(), "{} has finished", run.run.id);
            let labels: Vec<&str> = run
                .checks
                .iter()
                .map(|check| check.label.as_str())
                .collect();
            assert_eq!(labels, workflow.behaviors);
        }
        assert!(
            workflow
                .runs
                .windows(2)
                .all(|pair| pair[0].run.id > pair[1].run.id),
            "newest first"
        );
    }
}
