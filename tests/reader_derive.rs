//! The derivations, against row snapshots a real worker wrote while it ran the onboarding workflow,
//! was killed in the middle of a step, and was replaced (`tests/fixtures/store-rows`).

use std::collections::BTreeMap;
use std::path::Path;

use laravel::time::Timestamp;
use serde_json::Value;
use spinto::contracts::{
    Activity, AttemptOutcome, EntryKind, EntryStatus, FrontierKind, GraphNodeKind, Known,
    RunDetail, Source, TimelineKind, WaitEnd, WaitState,
};
use spinto::workflows::derive;
use spinto::workflows::redaction::{Names, PayloadPolicy};
use spinto::workflows::rows::{
    ResumeRow, RunPayloads, RunRecord, RunRow, Scope, StepRow, Tables, WaitRow,
};

/// A time as the store writes it: UTC without an offset.
fn at(text: &str) -> Timestamp {
    format!("{text}Z").parse().expect("a stored time")
}

fn time(value: &Value) -> Option<Timestamp> {
    value.as_str().map(at)
}

/// The run and steps of one snapshot.
fn snapshot(name: &str) -> (RunRow, Vec<StepRow>) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/store-rows")
        .join(name);
    let text = std::fs::read_to_string(path).expect("the snapshot exists");
    let mut section = "";
    let mut run = None;
    let mut steps = Vec::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("## ") {
            section = name;
            continue;
        }
        let row: Value = serde_json::from_str(line).expect("a JSON row");
        match section {
            "run" => {
                run = Some(RunRow {
                    id: row["id"].as_str().unwrap().into(),
                    workflow: row["workflow"].as_str().unwrap().into(),
                    connection: "database".into(),
                    queue: "default".into(),
                    status: row["status"].as_str().unwrap().into(),
                    error: row["error"].as_str().map(Into::into),
                    wake_at: time(&row["wake_at"]),
                    leased_until: time(&row["leased_until"]),
                    created_at: time(&row["created_at"]).unwrap(),
                    finished_at: time(&row["finished_at"]),
                    purge_data: false,
                    resumed: Some(false),
                    cut: None,
                });
            }
            "steps" => steps.push(StepRow {
                id: row["id"].as_i64().unwrap(),
                kind: row["kind"].as_str().unwrap().into(),
                name: row["name"].as_str().unwrap().into(),
                status: row["status"].as_str().unwrap().into(),
                tries: row["tries"].as_i64().unwrap(),
                output: None,
                error: row["error"].as_str().map(Into::into),
                wake_at: time(&row["wake_at"]),
                started_at: time(&row["started_at"]).unwrap(),
                finished_at: time(&row["finished_at"]),
                // The snapshots didn't capture outputs.
                output_read: false,
                timed_out: None,
            }),
            _ => {}
        }
    }

    (run.expect("a run row"), steps)
}

fn scope(read_at: &str) -> Scope {
    Scope {
        store: "database".into(),
        connection: None,
        tables: Tables::default(),
        read_at: at(read_at),
        source: Source::WorkflowStore,
    }
}

fn record(run: RunRow, steps: Vec<StepRow>) -> RunRecord {
    RunRecord {
        run,
        payloads: RunPayloads {
            input: Some(r#"{"customer_id":3,"billing_token":"tok_live_demo_3_secret"}"#.into()),
            context: Some(r#"{"logged":{"tenant":"acme"},"hidden":{"api_secret":"x"}}"#.into()),
            output: None,
        },
        steps,
        attributes: BTreeMap::from([("customer".into(), "3".into())]),
        waits: Some(Vec::new()),
        resumes: Some(Vec::new()),
        bounds: Vec::new(),
        names: Names::default(),
    }
}

#[test]
fn a_run_at_its_approval_wait_is_awaiting_a_resume() {
    let (run, steps) = snapshot("01-waiting-for-approval.jsonl");
    let scope = scope("2026-12-02T03:23:36.243");

    assert_eq!(
        derive::activity(&run, &steps, scope.read_at),
        Activity::AwaitingResume
    );
    let summary = derive::summary(
        &run,
        &steps,
        &BTreeMap::new(),
        &scope,
        &PayloadPolicy::default(),
    );
    let current = summary.current_entry.as_value().expect("a current entry");
    assert_eq!(current.id, "wait:customers.3.approval");
    assert_eq!(current.index, 4);
    assert_eq!(summary.tries, Known::None);
    assert_eq!(summary.waiting_for, ["customers.3.approval"]);
    assert_eq!(summary.finished_at, Known::NotYet);
    assert!(!summary.duration_is_final);
    assert_eq!(summary.duration_ms, 3535);
    assert_eq!(summary.last_activity_at, at("2026-12-02T03:23:35.747124"));

    let graph = derive::graph(&run, &steps, scope.read_at);
    assert_eq!(graph.frontier.kind, FrontierKind::Suspended);
    assert!(
        graph
            .frontier
            .label
            .contains("Waiting for customers.3.approval")
    );
    let last = graph.nodes.last().unwrap();
    assert_eq!(
        (last.id.as_str(), last.kind),
        ("run:frontier", GraphNodeKind::Frontier)
    );

    let timeline = derive::timeline(&run, &steps, None, &scope, &PayloadPolicy::default());
    let timeout = timeline.last().expect("events");
    assert_eq!(timeout.kind, TimelineKind::Scheduled);
    assert_eq!(timeout.at, at("2026-12-09T03:23:35.747124"));
    assert_eq!(timeout.field, "workflow_steps.wake_at");
    assert!(
        timeline
            .iter()
            .all(|event| event.kind == TimelineKind::Scheduled || event.at <= scope.read_at)
    );
}

#[test]
fn parallel_steps_that_overlapped_share_a_column() {
    let (run, steps) = snapshot("06-finished.jsonl");
    let graph = derive::graph(&run, &steps, at("2026-12-02T03:25:42.381"));
    let place = |id: &str| {
        let node = graph.nodes.iter().find(|node| node.id == id).unwrap();
        (node.column, node.lane)
    };

    assert_eq!(place("run:start"), (0, 0));
    assert_eq!(place("step:validate customer"), (1, 0));
    assert_eq!(place("step:create account"), (2, 0));
    assert_eq!(place("step:create billing profile"), (3, 0));
    assert_eq!(place("step:reserve subdomain"), (3, 1));
    assert_eq!(place("wait:customers.3.approval"), (4, 0));
    assert_eq!(place("step:provision workspace"), (5, 0));
    assert_eq!(place("step:build welcome pack"), (6, 0));
    assert_eq!(place("sleep:cooling-off period"), (7, 0));
    assert_eq!(place("step:send welcome email"), (8, 0));
    assert_eq!(place("run:end"), (9, 0));

    let edges: Vec<(&str, &str)> = graph
        .edges
        .iter()
        .map(|edge| (edge.from.as_str(), edge.to.as_str()))
        .collect();
    assert!(edges.contains(&("step:create account", "step:create billing profile")));
    assert!(edges.contains(&("step:create account", "step:reserve subdomain")));
    assert!(edges.contains(&("step:create billing profile", "wait:customers.3.approval")));
    assert!(edges.contains(&("step:reserve subdomain", "wait:customers.3.approval")));
    assert!(!edges.contains(&("step:create billing profile", "step:reserve subdomain")));
    assert_eq!(graph.frontier.kind, FrontierKind::Finished);
    assert_eq!(graph.nodes.last().unwrap().kind, GraphNodeKind::End);
}

#[test]
fn a_step_waiting_to_retry_shows_its_failed_try_and_when_it_tries_again() {
    let (run, steps) = snapshot("02-first-provisioning-failure.jsonl");
    let scope = scope("2026-12-02T03:23:38.981");
    let policy = PayloadPolicy::default();

    assert_eq!(
        derive::activity(&run, &steps, scope.read_at),
        Activity::RetryScheduled
    );
    let summary = derive::summary(&run, &steps, &BTreeMap::new(), &scope, &policy);
    assert_eq!(
        summary.current_entry.as_value().unwrap().id,
        "step:provision workspace"
    );
    assert_eq!(summary.tries, Known::value(1));
    assert_eq!(summary.failure, Known::NotYet);

    let entries = derive::entries(&run, &steps, &scope, &policy);
    let provision = entries
        .iter()
        .find(|entry| entry.name == "provision workspace")
        .unwrap();
    assert_eq!(provision.status, EntryStatus::Pending);
    assert_eq!(provision.duration_ms, Known::NotYet);
    assert_eq!(provision.attempts.len(), 1);
    let attempt = &provision.attempts[0];
    assert_eq!(attempt.outcome, AttemptOutcome::FailedWillRetry);
    assert_eq!(
        attempt.retry_at,
        Known::value(at("2026-12-02T03:23:43.784267"))
    );
    assert!(matches!(attempt.finished_at, Known::Unsupported { .. }));
    let Known::Value { value: error } = &attempt.error else {
        panic!("the try's error is kept")
    };
    assert_eq!(
        error.first_line,
        "the provisioning API answered 503 (controlled failure 1 of 2)"
    );

    let timeline = derive::timeline(&run, &steps, None, &scope, &policy);
    let retry = timeline
        .iter()
        .find(|event| event.label.starts_with("Retry"))
        .unwrap();
    assert_eq!(
        retry.kind,
        TimelineKind::Scheduled,
        "the retry is still in the future"
    );
    assert_eq!(retry.label, "Retry provision workspace (try 2)");
    assert_eq!(retry.at, at("2026-12-02T03:23:43.784267"));

    // Once the retry time has passed, it's due rather than scheduled.
    let later = derive::timeline(
        &run,
        &steps,
        None,
        &self::scope("2026-12-02T03:23:44"),
        &policy,
    );
    let retry = later
        .iter()
        .find(|event| event.label.starts_with("Retry"))
        .unwrap();
    assert_eq!(retry.kind, TimelineKind::RetryScheduled);
}

#[test]
fn a_running_step_has_no_row_until_its_try_ends() {
    let (run, steps) = snapshot("03-welcome-pack-running.jsonl");
    let now = at("2026-12-02T03:23:59.042");

    assert_eq!(derive::activity(&run, &steps, now), Activity::Running);
    assert!(steps.iter().all(|step| step.name != "build welcome pack"));
    let current = derive::current_entry(&run, &steps).unwrap();
    assert_eq!(
        steps[current].name, "provision workspace",
        "the last entry the run reached"
    );

    let frontier = derive::frontier(&run, &steps, now);
    assert_eq!(frontier.kind, FrontierKind::Running);
    assert!(
        frontier.label.contains("isn't recorded until its try ends"),
        "{}",
        frontier.label
    );
    assert!(!frontier.label.contains("lease expired"));

    // After the killed worker's lease ran out, the frontier says so.
    let (run, steps) = snapshot("04-after-kill.jsonl");
    let frontier = derive::frontier(&run, &steps, at("2026-12-02T03:24:58"));
    assert!(
        frontier
            .label
            .contains("lease expired at 2026-12-02T03:24:56.823669Z"),
        "{}",
        frontier.label
    );
}

#[test]
fn earlier_tries_are_counted_but_their_errors_and_times_are_gone() {
    let (run, steps) = snapshot("06-finished.jsonl");
    let scope = scope("2026-12-02T03:25:42.381");
    let entries = derive::entries(&run, &steps, &scope, &PayloadPolicy::default());
    let provision = entries
        .iter()
        .find(|entry| entry.name == "provision workspace")
        .unwrap();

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
    for earlier in &provision.attempts[..2] {
        assert!(matches!(earlier.error, Known::Unsupported { .. }));
        assert!(matches!(earlier.finished_at, Known::Unsupported { .. }));
        assert_eq!(earlier.source, Source::Derived);
    }
    let last = &provision.attempts[2];
    assert_eq!(
        last.finished_at,
        Known::value(at("2026-12-02T03:23:56.826071"))
    );
    assert_eq!(last.error, Known::None);
    assert_eq!(last.source, Source::WorkflowStore);
    // First reached to finished, so the backoff between tries is included.
    assert_eq!(provision.duration_ms, Known::value(18_045));

    // The welcome pack ran twice (the first try's worker was killed), but the runtime counts one.
    let pack = entries
        .iter()
        .find(|entry| entry.name == "build welcome pack")
        .unwrap();
    assert_eq!(pack.tries, 1);
    assert_eq!(pack.attempts.len(), 1);
    assert_eq!(
        pack.started_at,
        at("2026-12-02T03:24:59.342542"),
        "the recorded try's start"
    );

    let sleep = entries
        .iter()
        .find(|entry| entry.kind_raw == "sleep")
        .unwrap();
    assert!(sleep.attempts.is_empty());
}

#[test]
fn the_finished_runs_timeline_is_ordered_and_names_its_columns() {
    let (run, steps) = snapshot("06-finished.jsonl");
    let scope = scope("2026-12-02T03:25:42.381");
    let timeline = derive::timeline(&run, &steps, None, &scope, &PayloadPolicy::default());

    assert_eq!(timeline.first().unwrap().kind, TimelineKind::RunCreated);
    assert_eq!(timeline.first().unwrap().field, "workflow_runs.created_at");
    assert_eq!(timeline.last().unwrap().kind, TimelineKind::RunCompleted);
    assert_eq!(timeline.last().unwrap().field, "workflow_runs.finished_at");
    assert!(timeline.windows(2).all(|pair| pair[0].at <= pair[1].at));
    assert!(
        timeline
            .iter()
            .enumerate()
            .all(|(seq, event)| event.seq as usize == seq)
    );
    assert!(
        timeline
            .iter()
            .all(|event| event.kind != TimelineKind::Scheduled)
    );

    let resumed = timeline
        .iter()
        .find(|event| event.kind == TimelineKind::WaitResumed)
        .unwrap();
    assert_eq!(resumed.at, at("2026-12-02T03:23:38.779667"));
    assert_eq!(
        resumed.entry_id.as_deref(),
        Some("wait:customers.3.approval")
    );
    let woke = timeline
        .iter()
        .find(|event| event.label == "Woke from cooling-off period")
        .unwrap();
    assert_eq!(
        woke.detail.as_deref(),
        Some("Woke 2023 ms after its scheduled time.")
    );
    let provision = timeline
        .iter()
        .find(|event| event.label == "Finished provision workspace")
        .unwrap();
    assert!(
        provision
            .detail
            .as_deref()
            .unwrap()
            .contains("Succeeded on try 3")
    );

    // Same instant: an entry is reached before it finishes, and journal order breaks other ties.
    let billing = timeline
        .iter()
        .position(|event| event.label == "Reached create billing profile")
        .unwrap();
    let subdomain = timeline
        .iter()
        .position(|event| event.label == "Reached reserve subdomain")
        .unwrap();
    assert!(billing < subdomain);

    let summary = derive::summary(
        &run,
        &steps,
        &BTreeMap::new(),
        &scope,
        &PayloadPolicy::default(),
    );
    assert_eq!(summary.duration_ms, 128_667);
    assert!(summary.duration_is_final);
    assert_eq!(summary.activity, Activity::Finished);
    assert_eq!(
        summary.current_entry.as_value().unwrap().id,
        "step:send welcome email"
    );
    assert_eq!(summary.last_activity_at, at("2026-12-02T03:25:41.375677"));
}

#[test]
fn a_failed_run_is_at_the_entry_that_failed() {
    let (mut run, mut steps) = snapshot("02-first-provisioning-failure.jsonl");
    run.status = "failed".into();
    run.wake_at = None;
    run.finished_at = Some(at("2026-12-02T03:24:00"));
    run.error = Some(
        "the step `provision workspace` failed: the provisioning API answered 503\nmore detail"
            .into(),
    );
    let provision = steps.last_mut().unwrap();
    provision.status = "failed".into();
    provision.tries = 3;
    provision.wake_at = None;
    provision.finished_at = run.finished_at;
    let scope = scope("2026-12-02T03:25:00");
    let policy = PayloadPolicy::default();

    let summary = derive::summary(&run, &steps, &BTreeMap::new(), &scope, &policy);
    assert_eq!(
        summary.current_entry.as_value().unwrap().id,
        "step:provision workspace"
    );
    let Known::Value { value: failure } = &summary.failure else {
        panic!("a failure")
    };
    assert_eq!(
        failure.first_line,
        "the step `provision workspace` failed: the provisioning API answered 503"
    );

    let entries = derive::entries(&run, &steps, &scope, &policy);
    let outcomes: Vec<_> = entries
        .last()
        .unwrap()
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
    let timeline = derive::timeline(&run, &steps, None, &scope, &policy);
    assert_eq!(timeline.last().unwrap().kind, TimelineKind::RunFailed);
    assert!(
        timeline
            .iter()
            .any(|event| event.kind == TimelineKind::EntryFailed)
    );
}

#[test]
fn a_purged_wait_is_resumed_only_when_the_times_prove_it() {
    let (mut run, steps) = snapshot("06-finished.jsonl");
    run.purge_data = true;
    let mut wait = steps
        .iter()
        .find(|step| step.kind == "wait")
        .unwrap()
        .clone();
    wait.output_read = true;

    // It ended days before its timeout, so a resume ended it.
    assert_eq!(derive::timed_out(&wait, true), Some(false));
    // Ending after the timeout could be either.
    wait.finished_at = Some(at("2026-12-09T03:23:36"));
    assert_eq!(derive::timed_out(&wait, true), None);
    // Without a purge, no output means it timed out.
    assert_eq!(derive::timed_out(&wait, false), Some(true));

    let mut steps = steps;
    for step in &mut steps {
        step.output_read = true;
    }
    let mut record = record(run, steps);
    let detail = |record: &RunRecord| {
        derive::detail(
            record,
            &scope("2026-12-02T03:25:42"),
            &PayloadPolicy::default(),
        )
    };
    let wait = |detail: &RunDetail| {
        let entry = detail
            .entries
            .iter()
            .find(|entry| entry.kind == EntryKind::Wait);
        entry.unwrap().clone()
    };
    let read = detail(&record);
    assert_eq!(read.waits[0].state, WaitState::Resumed);
    assert!(matches!(
        read.waits[0].resumed_at,
        Known::Unavailable { .. }
    ));
    assert_eq!(wait(&read).ended_by, Known::value(WaitEnd::Resumed));
    assert_eq!(wait(&read).timed_out, Some(false));

    // The entry says as little as the wait does, in JSON too.
    let index = record
        .steps
        .iter()
        .position(|step| step.kind == "wait")
        .unwrap();
    record.steps[index].finished_at = Some(at("2026-12-09T03:23:36"));
    let detail = detail(&record);
    assert_eq!(detail.waits[0].state, WaitState::Unknown);
    let json = serde_json::to_value(wait(&detail)).unwrap();
    assert_eq!(json["endedBy"]["state"], "unavailable");
    assert_eq!(json.get("timedOut"), None);
    assert!(matches!(detail.input, Known::Unavailable { .. }));
    assert!(matches!(detail.output, Known::Unavailable { .. }));
    assert!(matches!(detail.context_keys, Known::Unavailable { .. }));
    assert!(
        detail
            .entries
            .iter()
            .all(|entry| matches!(entry.output, Known::Unavailable { .. }))
    );
    assert!(detail.run.purged);
}

#[test]
fn waits_report_delivered_values_and_claimed_tokens() {
    let (run, steps) = snapshot("01-waiting-for-approval.jsonl");
    let scope = scope("2026-12-02T03:23:36.3");
    let delivered = at("2026-12-02T03:23:36.29");
    let waits = [
        WaitRow {
            token: "customers.3.approval".into(),
            number: Some(1),
            resumed_at: Some(delivered),
        },
        WaitRow {
            token: "customers.3.documents".into(),
            number: None,
            resumed_at: None,
        },
    ];
    let resumes = [ResumeRow {
        token: "customers.3.approval".into(),
        number: 1,
        created_at: delivered,
    }];

    let mut record = record(run, steps);
    record.waits = Some(waits.into());
    record.resumes = Some(resumes.into());
    let conditions = derive::waits(&record, &scope);
    assert_eq!(conditions.len(), 2);
    assert_eq!(
        conditions[0].state,
        WaitState::Resumed,
        "delivered, not read yet"
    );
    assert_eq!(conditions[0].resumed_at, Known::value(delivered));
    assert_eq!(
        conditions[0].timeout_at,
        Known::value(at("2026-12-09T03:23:35.747124"))
    );
    assert_eq!(
        conditions[0].provenance.table.as_deref(),
        Some("workflow_resumes")
    );
    assert_eq!(conditions[1].state, WaitState::Claimed);
    assert_eq!(conditions[1].entry_id, Known::NotYet);

    let detail = derive::detail(&record, &scope, &PayloadPolicy::default());
    assert_eq!(detail.context_keys, Known::value(vec!["tenant".to_owned()]));
    let Known::Value { value: input } = &detail.input else {
        panic!("an input")
    };
    assert_eq!(input.redacted_paths, ["/billing_token"]);
    assert_eq!(detail.output, Known::NotYet);
    assert_eq!(detail.error, Known::NotYet);
    let entry = &detail.entries[0];
    assert_eq!(
        entry.provenance.key.as_deref(),
        Some("run_id=01a234c7-65e3-7c96-8b40-f1ee6d1bd59e, kind=step, name=validate customer")
    );
    assert_eq!(entry.provenance.table.as_deref(), Some("workflow_steps"));
}

#[test]
fn activity_comes_from_the_status_and_the_pending_entry() {
    let (mut run, steps) = snapshot("01-waiting-for-approval.jsonl");

    run.status = "pending".into();
    assert_eq!(
        derive::activity(&run, &steps, run.created_at),
        Activity::Queued
    );
    run.status = "completed".into();
    assert_eq!(
        derive::activity(&run, &steps, run.created_at),
        Activity::Finished
    );
    run.status = "paused".into();
    assert_eq!(
        derive::activity(&run, &steps, run.created_at),
        Activity::Unknown
    );

    run.status = "waiting".into();
    let mut sleeping = steps.clone();
    sleeping.last_mut().unwrap().kind = "sleep".into();
    assert_eq!(
        derive::activity(&run, &sleeping, run.created_at),
        Activity::Sleeping
    );
    let finished: Vec<StepRow> = steps[..4].to_vec();
    assert_eq!(
        derive::activity(&run, &finished, run.created_at),
        Activity::Unknown
    );
}

#[test]
fn a_waiting_run_past_its_wake_time_is_overdue() {
    let (run, steps) = snapshot("01-waiting-for-approval.jsonl");
    let wake_at = run.wake_at.expect("the approval wait has a timeout");

    let before = Timestamp::from_microsecond(wake_at.as_microsecond() - 1).unwrap();
    assert_eq!(
        derive::activity(&run, &steps, before),
        Activity::AwaitingResume
    );
    assert_eq!(derive::activity(&run, &steps, wake_at), Activity::Overdue);
    let frontier = derive::frontier(&run, &steps, wake_at);
    assert!(frontier.label.starts_with("Overdue"), "{}", frontier.label);
}

#[test]
fn a_waiting_run_with_a_delivered_value_waits_for_a_worker() {
    let (mut run, steps) = snapshot("01-waiting-for-approval.jsonl");
    run.resumed = Some(true);

    assert_eq!(
        derive::activity(&run, &steps, run.created_at),
        Activity::AwaitingWorker
    );
    let frontier = derive::frontier(&run, &steps, run.created_at);
    assert!(
        frontier.label.contains("waits for a worker"),
        "{}",
        frontier.label
    );
}

#[test]
fn a_running_run_past_its_lease_has_lost_its_worker() {
    let (mut run, steps) = snapshot("03-welcome-pack-running.jsonl");
    let leased_until = at("2026-12-02T03:24:00");
    run.leased_until = Some(leased_until);

    let before = Timestamp::from_microsecond(leased_until.as_microsecond() - 1).unwrap();
    assert_eq!(derive::activity(&run, &steps, before), Activity::Running);
    assert_eq!(
        derive::activity(&run, &steps, leased_until),
        Activity::LeaseLapsed
    );
    run.leased_until = None;
    assert_eq!(
        derive::activity(&run, &steps, leased_until),
        Activity::Running
    );
}

#[test]
fn observed_entry_names_merge_by_position() {
    let runs = [
        vec![
            "validate".to_owned(),
            "account".into(),
            "notify rejection".into(),
        ],
        vec![
            "validate".to_owned(),
            "account".into(),
            "provision".into(),
            "welcome".into(),
        ],
    ];

    assert_eq!(
        spinto::workflows::reader::observed_order(&runs),
        [
            "validate",
            "account",
            "notify rejection",
            "provision",
            "welcome"
        ]
    );
}

/// C10, R2: a real waiting run whose wait token, an inbox value of it and a step name look like
/// credentials. Every name is replaced whole and numbered by when the run reached it, the same
/// token gets the same number in its wait, inbox and table rows, and the run says what it replaced.
#[test]
fn credential_names_are_replaced_and_numbered_per_run() {
    let (run, mut steps) = snapshot("01-waiting-for-approval.jsonl");
    let secret = "sk_live_approval_000042";
    steps[1].name = format!("charge {secret}");
    let wait = steps.len() - 1;
    steps[wait].name = secret.into();
    let mut inbox = steps[wait].clone();
    inbox.id += 1;
    inbox.kind = "inbox".into();
    inbox.name = format!("{secret} #2");
    steps.push(inbox);
    let mut record = record(run, steps);
    record
        .attributes
        .insert("sk_live_attrname_000042".into(), "x".into());
    record.waits = Some(vec![
        WaitRow {
            token: secret.into(),
            number: Some(1),
            resumed_at: None,
        },
        WaitRow {
            token: "pk_test_claimed_only_0001".into(),
            number: None,
            resumed_at: None,
        },
    ]);
    record.resumes = Some(vec![ResumeRow {
        token: secret.into(),
        number: 2,
        created_at: at("2026-12-02T03:23:36.000"),
    }]);

    let mut names = Names::default();
    derive::show_names(
        &mut names,
        &mut record.steps,
        record.waits.as_deref_mut().unwrap(),
        record.resumes.as_deref_mut().unwrap(),
    );
    let shown: Vec<&str> = record.steps.iter().map(|step| step.name.as_str()).collect();
    assert_eq!(shown[0], "validate customer", "plain names stay");
    assert_eq!(shown[1], "[redacted 1]");
    assert_eq!(&shown[wait..], ["[redacted 2]", "[redacted 2] #2"]);
    let tokens: Vec<&str> = record
        .waits
        .iter()
        .flatten()
        .map(|row| row.token.as_str())
        .collect();
    assert_eq!(tokens, ["[redacted 2]", "[redacted 3]"]);
    assert_eq!(record.resumes.as_ref().unwrap()[0].token, "[redacted 2]");
    assert_eq!(
        names.show(secret),
        "[redacted 2]",
        "a later reader of the run gets the same number"
    );
    assert_eq!(
        names.show("[redacted 2]"),
        "[redacted 4]",
        "a stored name never poses as a replacement"
    );
    assert!(
        !format!("{names:?}").contains("sk_live"),
        "Debug never prints a name"
    );

    let scope = scope("2026-12-02T03:23:36.243");
    let detail = derive::detail(&record, &scope, &PayloadPolicy::default());
    let json = serde_json::to_string(&detail).expect("serializes");
    assert!(
        !json.contains("sk_live") && !json.contains("pk_test"),
        "{json}"
    );
    let ids: Vec<&str> = detail
        .entries
        .iter()
        .map(|entry| entry.id.as_str())
        .collect();
    let mut unique = ids.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ids.len(), "entry IDs stay unique: {ids:?}");
    assert_eq!(detail.run.waiting_for, ["[redacted 2]"]);
    assert!(
        detail
            .waits
            .iter()
            .any(|wait| wait.token == "[redacted 3]" && wait.state == WaitState::Claimed),
        "a token the run only claimed is replaced too"
    );

    let check = derive::names_check(&record, &scope).expect("the run says what it replaced");
    assert_eq!(check.id, "redacted-names");
    for path in [
        "workflow_steps.name of `step:[redacted 1]`, `wait:[redacted 2]`, `inbox:[redacted 2] #2`",
        "workflow_waits.token of 2 rows",
        "workflow_resumes.token of 1 row",
        "workflow_attributes.name of 1 row",
    ] {
        assert!(check.detail.contains(path), "`{path}` in: {}", check.detail);
    }
    assert_eq!(detail.evidence, [check]);

    let (run, steps) = snapshot("01-waiting-for-approval.jsonl");
    let plain = self::record(run, steps);
    assert_eq!(
        derive::names_check(&plain, &scope),
        None,
        "nothing to say when nothing was replaced"
    );
}

/// A run that ended while it waited, as a cancelled run's rows read: its wait entry is still
/// `pending` with a timeout days ahead. It waits for nothing: no token in `waitingFor`, and the wait
/// is abandoned, with no timeout and no resume.
#[test]
fn a_run_that_ended_while_waiting_waits_for_nothing() {
    let scope = scope("2026-12-02T03:23:36.243");
    for status in ["cancelled", "failed", "completed"] {
        let (mut run, mut steps) = snapshot("01-waiting-for-approval.jsonl");
        run.status = status.into();
        run.finished_at = Some(at("2026-12-02T03:23:36.000"));
        // As the Postgres reader reads them, outputs included.
        for step in &mut steps {
            step.output_read = true;
        }

        let summary = derive::summary(
            &run,
            &steps,
            &BTreeMap::new(),
            &scope,
            &PayloadPolicy::default(),
        );
        assert_eq!(summary.waiting_for, Vec::<String>::new(), "{status}");

        let mut without_tokens = record(run.clone(), steps.clone());
        without_tokens.waits = None;
        without_tokens.resumes = None;
        let conditions = derive::waits(&without_tokens, &scope);
        assert_eq!(conditions.len(), 1, "{status}");
        assert_eq!(conditions[0].state, WaitState::Abandoned, "{status}");
        assert_eq!(conditions[0].timeout_at, Known::None, "{status}");
        assert_eq!(conditions[0].resumed_at, Known::None, "{status}");

        // The journal, the graph and the timeline say the same: the wait was abandoned when the
        // run ended, never finished, lasted until the run's end, and has nothing scheduled.
        let entries = derive::entries(&run, &steps, &scope, &PayloadPolicy::default());
        let wait = entries.last().expect("the wait is the last entry");
        assert_eq!(wait.status, EntryStatus::Abandoned, "{status}");
        assert_eq!(wait.status_raw, "pending", "{status}");
        assert_eq!(wait.finished_at, Known::None, "{status}");
        assert_eq!(wait.wake_at, Known::None, "{status}");
        // The stored timeout stopped applying, but a replay of the run before its end still shows it.
        assert_eq!(
            wait.lapsed_wake_at,
            steps.last().unwrap().wake_at,
            "{status}"
        );
        assert!(wait.lapsed_wake_at.is_some(), "{status}");
        // Its output will never come, so it is none rather than not yet.
        assert_eq!(wait.output, Known::None, "{status}");
        assert_eq!(
            wait.duration_ms,
            Known::value(derive::duration_ms(
                wait.started_at,
                run.finished_at.unwrap()
            )),
            "{status}"
        );
        assert_eq!(
            summary
                .current_entry
                .as_value()
                .map(|current| current.status),
            Some(EntryStatus::Abandoned),
            "{status}"
        );

        let graph = derive::graph(&run, &steps, scope.read_at);
        let node = graph
            .nodes
            .iter()
            .find(|node| node.id == wait.id)
            .expect("the wait is on the graph");
        assert_eq!(node.status, Some(EntryStatus::Abandoned), "{status}");

        let timeline = derive::timeline(&run, &steps, None, &scope, &PayloadPolicy::default());
        assert!(
            timeline
                .iter()
                .all(|event| event.kind != TimelineKind::Scheduled),
            "{status}: {timeline:?}"
        );
        let reached = timeline
            .iter()
            .find(|event| event.entry_id.as_deref() == Some(wait.id.as_str()))
            .expect("the wait was reached");
        assert!(
            reached.detail.as_deref().is_some_and(
                |detail| detail.starts_with("Abandoned") && !detail.contains("Times out")
            ),
            "{status}: {reached:?}"
        );
        // Until the run ended, the event read as a wait with its timeout.
        let earlier = reached
            .earlier
            .as_ref()
            .expect("the wait read as pending earlier");
        assert_eq!(earlier.until, run.finished_at.unwrap(), "{status}");
        assert_eq!(earlier.kind, TimelineKind::EntryReached, "{status}");
        assert!(
            earlier
                .detail
                .as_deref()
                .is_some_and(|detail| detail.starts_with("Times out at")),
            "{status}: {earlier:?}"
        );
    }

    // The same rows while the run waits still wait, with their timeout.
    let (run, steps) = snapshot("01-waiting-for-approval.jsonl");
    let mut whole = record(run.clone(), steps.clone());
    let conditions = derive::waits(&whole, &scope);
    assert_eq!(conditions[0].state, WaitState::Waiting);
    assert_eq!(conditions[0].resumed_at, Known::NotYet);

    // Without the token tables, the value may have arrived, and the entry, the run and its next step
    // say so.
    whole.waits = None;
    whole.resumes = None;
    whole.run.resumed = None;
    let unread = derive::detail(&whole, &scope, &PayloadPolicy::default());
    assert_eq!(unread.waits[0].state, WaitState::Unknown);
    assert!(matches!(unread.waits[0].resumed_at, Known::Unknown { .. }));
    assert_eq!(unread.run.activity, Activity::Unknown);
    assert_eq!(unread.facts.execution.activity, Activity::Unknown);
    assert!(
        unread
            .graph
            .frontier
            .label
            .contains("Its value may have arrived"),
        "{}",
        unread.graph.frontier.label
    );

    assert!(conditions[0].timeout_at.as_value().is_some());
    let entries = derive::entries(&run, &steps, &scope, &PayloadPolicy::default());
    let wait = entries.last().expect("the wait is the last entry");
    assert_eq!(wait.status, EntryStatus::Pending);
    assert_eq!(wait.finished_at, Known::NotYet);
    assert!(wait.wake_at.as_value().is_some());
    let timeline = derive::timeline(&run, &steps, None, &scope, &PayloadPolicy::default());
    assert!(
        timeline
            .iter()
            .any(|event| event.kind == TimelineKind::Scheduled)
    );
}
