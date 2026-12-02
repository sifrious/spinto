//! The pure rules over Spinto's observations: tries and interruptions, merging them into a run's
//! entries, job history, throughput, worker liveness and trace links.

use std::time::Duration;

use laravel::time::Timestamp;
use spinto::contracts::observations::WorkerLiveness;
use spinto::contracts::{Attempt, AttemptOutcome, Known, Provenance, Source};
use spinto::observations::derive::{self, TryState};
use spinto::observations::rows::{ObservationRow, SightingRow};
use spinto::workflows::redaction::{Names, PayloadPolicy};

const RUN: &str = "019ae0b2-5c41-7d3a-9e11-3f7c2a8b6d10";

fn at(text: &str) -> Timestamp {
    format!("{text}Z").parse().unwrap()
}

fn row(kind: &str, part: &str, attempt: i64, time: &str) -> ObservationRow {
    ObservationRow {
        kind: kind.into(),
        subject: RUN.into(),
        part: part.into(),
        attempt,
        at: at(time),
        job: None,
        job_attempt: None,
        name: "customers.onboard".into(),
        outcome: None,
        duration_ms: None,
        error_line: None,
        queue: None,
        trace_id: None,
    }
}

fn in_job(mut row: ObservationRow, job: &str, attempt: i64) -> ObservationRow {
    row.job = Some(job.into());
    row.job_attempt = Some(attempt);
    row
}

fn ended(mut row: ObservationRow, outcome: &str, ms: i64) -> ObservationRow {
    row.outcome = Some(outcome.into());
    row.duration_ms = Some(ms);
    row
}

fn job_attempt(job: &str, attempt: i64, outcome: &str, time: &str) -> ObservationRow {
    ObservationRow {
        kind: "job-attempt".into(),
        subject: job.into(),
        part: String::new(),
        attempt,
        at: at(time),
        job: None,
        job_attempt: None,
        name: "laravel.workflow.advance.v1".into(),
        outcome: Some(outcome.into()),
        duration_ms: Some(1200),
        error_line: None,
        queue: Some("default".into()),
        trace_id: None,
    }
}

fn provenance() -> Provenance {
    Provenance {
        source: Source::Observation,
        store: "spinto".into(),
        connection: None,
        table: Some("spinto_observations".into()),
        key: None,
        read_at: at("2026-12-02T10:00:00"),
    }
}

/// A worker killed in `build welcome pack`: job 7's first attempt started the try and never
/// settled; its second attempt ran the try again and finished it.
fn killed_worker() -> Vec<ObservationRow> {
    let pack = "step:build welcome pack";
    vec![
        in_job(
            row("step-started", pack, 1, "2026-12-02T09:00:00"),
            "database:7",
            1,
        ),
        in_job(
            row("step-started", pack, 1, "2026-12-02T09:01:05"),
            "database:7",
            2,
        ),
        in_job(
            ended(
                row("step-try", pack, 1, "2026-12-02T09:01:25"),
                "succeeded",
                20_000,
            ),
            "database:7",
            2,
        ),
        in_job(
            ended(
                row("advance", "", 0, "2026-12-02T09:01:25.5"),
                "succeeded",
                20_600,
            ),
            "database:7",
            2,
        ),
        job_attempt("database:7", 2, "succeeded", "2026-12-02T09:01:25.6"),
    ]
}

#[test]
fn a_try_whose_job_attempt_ended_without_it_was_interrupted() {
    let tries = derive::tries(RUN, &killed_worker(), false);

    let states: Vec<_> = tries
        .iter()
        .map(|observed| (observed.number, observed.state))
        .collect();
    assert_eq!(
        states,
        [(1, TryState::Interrupted), (1, TryState::Succeeded)]
    );
    assert_eq!(tries[0].job_attempt, Some(1));
    assert_eq!(tries[1].started_at, Some(at("2026-12-02T09:01:05")));
}

#[test]
fn an_interrupted_try_is_known_from_the_first_observation_that_its_attempt_ended() {
    let tries = derive::tries(RUN, &killed_worker(), false);

    // The killed worker's try started at 09:00:00; nothing showed its job attempt had ended until
    // the job's second attempt started the step again.
    assert_eq!(tries[0].state, TryState::Interrupted);
    assert_eq!(tries[0].ended_seen_at, Some(at("2026-12-02T09:01:05")));
    assert_eq!(tries[1].ended_seen_at, None);
}

#[test]
fn a_started_try_is_running_until_its_attempt_ends_or_the_lease_lapses() {
    let rows = vec![in_job(
        row(
            "step-started",
            "step:build welcome pack",
            1,
            "2026-12-02T09:00:00",
        ),
        "database:7",
        1,
    )];

    assert_eq!(derive::tries(RUN, &rows, false)[0].state, TryState::Running);
    assert_eq!(
        derive::tries(RUN, &rows, true)[0].state,
        TryState::Interrupted
    );
}

#[test]
fn an_interrupted_try_goes_before_the_counted_try_that_repeated_it() {
    let tries = derive::tries(RUN, &killed_worker(), false);
    let current =
        derive::current_tries(&tries, "step:build welcome pack", at("2026-12-02T09:01:05"));
    let stored = [Attempt {
        number: 1,
        outcome: AttemptOutcome::Succeeded,
        error: Known::None,
        finished_at: Known::value(at("2026-12-02T09:01:25")),
        started_at: None,
        retry_at: Known::None,
        source: Source::WorkflowStore,
    }];

    let merged = derive::merge_attempts(&stored, &current, &PayloadPolicy::default());

    let outcomes: Vec<_> = merged
        .iter()
        .map(|attempt| (attempt.number, attempt.outcome, attempt.source))
        .collect();
    assert_eq!(
        outcomes,
        [
            (1, AttemptOutcome::Interrupted, Source::Observation),
            (1, AttemptOutcome::Succeeded, Source::Observation),
        ]
    );
    // Each try keeps when the observer saw it start; the store records no try's start.
    assert_eq!(merged[0].started_at, Some(at("2026-12-02T09:00:00")));
    assert_eq!(merged[1].started_at, Some(at("2026-12-02T09:01:05")));
}

#[test]
fn observed_earlier_tries_replace_the_unrecorded_ones() {
    let step = "step:provision workspace";
    let mut first = ended(
        row("step-try", step, 1, "2026-12-02T09:00:01"),
        "retrying",
        40,
    );
    first.error_line = Some("the provisioning API answered 503 on try 1".into());
    let rows = vec![
        row("step-started", step, 1, "2026-12-02T09:00:00.96"),
        first,
        row("step-started", step, 3, "2026-12-02T09:00:30"),
        ended(
            row("step-try", step, 3, "2026-12-02T09:00:30.05"),
            "succeeded",
            50,
        ),
    ];
    let tries = derive::tries(RUN, &rows, false);
    let current = derive::current_tries(&tries, step, at("2026-12-02T09:00:00.95"));
    let unrecorded = |number| Attempt {
        number,
        outcome: AttemptOutcome::Failed,
        error: Known::unsupported("the runtime keeps only the latest failed try's error"),
        finished_at: Known::unsupported("not recorded"),
        started_at: None,
        retry_at: Known::unsupported("not recorded"),
        source: Source::Derived,
    };
    let stored = [
        unrecorded(1),
        unrecorded(2),
        Attempt {
            number: 3,
            outcome: AttemptOutcome::Succeeded,
            error: Known::None,
            finished_at: Known::value(at("2026-12-02T09:00:30.05")),
            started_at: None,
            retry_at: Known::None,
            source: Source::WorkflowStore,
        },
    ];

    let merged = derive::merge_attempts(&stored, &current, &PayloadPolicy::default());

    assert_eq!(merged[0].source, Source::Observation);
    assert_eq!(
        merged[0].error.as_value().unwrap().first_line,
        "the provisioning API answered 503 on try 1"
    );
    assert_eq!(
        merged[0].finished_at,
        Known::value(at("2026-12-02T09:00:01"))
    );
    // Try 2 wasn't observed: it stays unrecorded, and says why.
    assert_eq!(merged[1].source, Source::Derived);
    let Known::Unsupported { reason } = &merged[1].error else {
        panic!("try 2's error is unrecorded")
    };
    assert!(reason.contains("didn't observe"), "{reason}");
    assert_eq!(merged[2].source, Source::Observation);
    assert_eq!(merged[2].outcome, AttemptOutcome::Succeeded);
}

#[test]
fn tries_from_before_a_retry_of_the_run_belong_to_the_deleted_entry() {
    let step = "step:provision workspace";
    let rows = vec![
        ended(
            row("step-try", step, 1, "2026-12-02T09:00:01"),
            "failed",
            30,
        ),
        ended(
            row("step-try", step, 1, "2026-12-02T09:05:01"),
            "succeeded",
            30,
        ),
    ];
    let tries = derive::tries(RUN, &rows, false);

    let current = derive::current_tries(&tries, step, at("2026-12-02T09:05:00.9"));

    assert_eq!(current.len(), 1);
    assert_eq!(current[0].state, TryState::Succeeded);
}

#[test]
fn job_history_lists_every_attempt_number_and_the_runs_it_advanced() {
    let rows = killed_worker();

    let history = derive::job_history(
        "database:7",
        &rows,
        None,
        &PayloadPolicy::default(),
        provenance(),
    )
    .unwrap();

    let attempts: Vec<_> = history
        .attempts
        .iter()
        .map(|attempt| (attempt.attempt, attempt.source))
        .collect();
    assert_eq!(
        attempts,
        [(1, Source::Observation), (2, Source::Observation)]
    );
    // The first attempt's worker was killed: the queue never settled it.
    assert!(matches!(history.attempts[0].outcome, Known::Unknown { .. }));
    assert_eq!(history.attempts[0].runs, [RUN]);
    assert_eq!(
        history.attempts[1].outcome,
        Known::value("succeeded".to_owned())
    );
    let links: Vec<_> = history
        .runs
        .iter()
        .map(|link| (link.job_attempt, link.advanced_at.as_value().is_some()))
        .collect();
    assert_eq!(links, [(1, false), (2, true)]);

    let unseen = derive::job_history(
        "database:7",
        &[job_attempt(
            "database:7",
            3,
            "succeeded",
            "2026-12-02T09:03:00",
        )],
        None,
        &PayloadPolicy::default(),
        provenance(),
    )
    .unwrap();
    assert_eq!(unseen.attempts.len(), 3);
    assert_eq!(unseen.attempts[0].source, Source::Derived);
}

/// `queue:retry` starts a job's count again, so one job can settle attempt 1 twice. Both are
/// attempts: neither the list nor the job's history may keep only one of them.
#[test]
fn a_retried_jobs_repeated_attempt_numbers_are_separate_attempts() {
    let job = "database:7";
    let mut failed = job_attempt(job, 1, "failed", "2026-12-02T09:00:09.9");
    failed.kind = "job-failed".into();
    failed.error_line = Some("the mail server refused the message".into());
    let mut rows = vec![
        failed,
        job_attempt(job, 1, "failed", "2026-12-02T09:00:10"),
        in_job(
            ended(
                row("advance", "", 0, "2026-12-02T09:30:09"),
                "succeeded",
                900,
            ),
            job,
            1,
        ),
        job_attempt(job, 1, "succeeded", "2026-12-02T09:30:10"),
    ];
    let settled = |rows: &[ObservationRow]| -> Vec<ObservationRow> {
        rows.iter()
            .filter(|row| row.kind == "job-attempt")
            .cloned()
            .collect()
    };
    let outcomes = |attempts: &[spinto::contracts::observations::JobAttempt]| -> Vec<String> {
        attempts
            .iter()
            .map(|attempt| attempt.outcome.as_value().unwrap().clone())
            .collect()
    };

    let history =
        derive::job_history(job, &rows, None, &PayloadPolicy::default(), provenance()).unwrap();
    assert_eq!(outcomes(&history.attempts), ["failed", "succeeded"]);
    // What ran inside an attempt belongs to the one that ended after it.
    assert!(history.attempts[0].error.as_value().is_some());
    assert_eq!(history.attempts[1].error, Known::None);
    assert!(history.attempts[0].runs.is_empty());
    assert_eq!(history.attempts[1].runs, [RUN]);

    // Two attempts, then the job put back and settled on its first: the order they ended in.
    let mut twice = rows.clone();
    twice.insert(2, job_attempt(job, 2, "failed", "2026-12-02T09:10:00"));
    let history =
        derive::job_history(job, &twice, None, &PayloadPolicy::default(), provenance()).unwrap();
    let numbers: Vec<u32> = history
        .attempts
        .iter()
        .map(|attempt| attempt.attempt)
        .collect();
    assert_eq!(numbers, [1, 2, 1]);

    // The list keeps the order the rows came in, which is the order the next page goes on from.
    rows.reverse();
    let listed = derive::job_attempt_list(&settled(&rows), &[], None, &PayloadPolicy::default());
    assert_eq!(outcomes(&listed), ["succeeded", "failed"]);
}

#[test]
fn the_attempt_tree_nests_tries_in_advances_in_job_attempts() {
    let rows = killed_worker();
    let tries = derive::tries(RUN, &rows, false);

    let tree = derive::attempt_tree(
        RUN,
        &rows,
        &tries,
        Vec::new(),
        Some("http://localhost:16686/trace/{trace_id}"),
        &PayloadPolicy::default(),
        provenance(),
    );

    assert_eq!(tree.job_attempts.len(), 2);
    let killed = &tree.job_attempts[0];
    assert_eq!(killed.attempt.as_value().unwrap().attempt, 1);
    assert!(matches!(killed.advances[0].outcome, Known::Unknown { .. }));
    assert_eq!(
        killed.advances[0].tries[0].outcome,
        Known::value(AttemptOutcome::Interrupted)
    );
    let finished = &tree.job_attempts[1];
    assert_eq!(
        finished.advances[0].outcome,
        Known::value("succeeded".to_owned())
    );
    assert_eq!(
        finished.advances[0].tries[0].outcome,
        Known::value(AttemptOutcome::Succeeded)
    );
    assert_eq!(tree.links.len(), 2);
}

#[test]
fn trace_links_say_when_tracing_isnt_configured() {
    let linked = derive::trace_link(
        Some("4bf92f3577b34da6a3ce929d0e0e4736"),
        Some("http://localhost:16686/trace/{trace_id}"),
    );
    assert_eq!(
        linked.as_value().unwrap().url,
        Known::value("http://localhost:16686/trace/4bf92f3577b34da6a3ce929d0e0e4736".to_owned())
    );

    let Known::Unsupported { reason } = derive::trace_link(None, Some("http://x/{trace_id}"))
    else {
        panic!("no trace ID")
    };
    assert!(reason.starts_with("Tracing isn't configured"));
    let no_viewer = derive::trace_link(Some("4bf92f3577b34da6a3ce929d0e0e4736"), None);
    assert!(matches!(
        no_viewer.as_value().unwrap().url,
        Known::Unsupported { .. }
    ));
}

#[test]
fn a_worker_is_not_seen_after_two_missed_check_ins() {
    let sighting = SightingRow {
        host: "web-1".into(),
        pid: 4242,
        started_at: at("2026-12-02T09:00:00"),
        connection: "database".into(),
        queues: r#"["default","mail"]"#.into(),
        last_seen_at: at("2026-12-02T09:10:00"),
    };
    let every = Duration::from_secs(30);

    let seen = derive::worker(&sighting, at("2026-12-02T09:11:00"), every);
    assert_eq!(seen.liveness, WorkerLiveness::Seen);
    assert_eq!(seen.queues, ["default", "mail"]);
    let gone = derive::worker(&sighting, at("2026-12-02T09:11:00.001"), every);
    assert_eq!(gone.liveness, WorkerLiveness::NotSeen);
}

#[test]
fn throughput_counts_by_name_and_outcome_and_says_what_it_counted() {
    let counts = [
        (
            "laravel.workflow.advance.v1".to_owned(),
            "succeeded".to_owned(),
            8,
        ),
        (
            "laravel.workflow.advance.v1".to_owned(),
            "released".to_owned(),
            2,
        ),
        ("mail.send".to_owned(), "failed".to_owned(), 1),
    ];
    let durations = [
        ("laravel.workflow.advance.v1".to_owned(), 100),
        ("laravel.workflow.advance.v1".to_owned(), 300),
        ("mail.send".to_owned(), 50),
    ];

    let throughput = derive::throughput(
        "1h",
        at("2026-12-02T09:00:00"),
        at("2026-12-02T10:00:00"),
        &counts,
        &durations,
        10_000,
        false,
    );

    assert_eq!(throughput.attempts, 11);
    assert_eq!(throughput.by_outcome["succeeded"], 8);
    assert!((throughput.per_minute - 0.18).abs() < f64::EPSILON);
    assert_eq!(throughput.jobs[0].name, "laravel.workflow.advance.v1");
    assert_eq!(throughput.jobs[0].durations.max_ms, Known::value(300));
    assert_eq!(throughput.durations.count, 3);
    assert!(throughput.aggregation[0].contains("JobProcessed"));
}

#[test]
fn retention_starts_whole_days_before_now() {
    assert_eq!(
        derive::retained_since(at("2026-12-09T10:00:00"), 7),
        at("2026-12-02T10:00:00")
    );
    assert_eq!(
        derive::retained_since(at("2026-12-09T10:00:00"), 0),
        at("2026-12-08T10:00:00")
    );
}

/// C10: an observed step whose name looks like a credential gets the number the run's journal gave
/// it, so its tries still join their entry, and a step the journal hasn't recorded yet gets the
/// next number. No observed name leaves the server raw.
#[test]
fn observed_step_names_get_the_journals_replacements() {
    let mut names = Names::default();
    assert_eq!(names.show("charge sk_live_card_000042"), "[redacted 1]");
    let mut rows = vec![
        ended(
            row(
                "step-try",
                "step:charge sk_live_card_000042",
                1,
                "2026-12-02T09:00:01",
            ),
            "succeeded",
            40,
        ),
        row(
            "step-started",
            "step:refund sk_live_card_000043",
            1,
            "2026-12-02T09:00:02",
        ),
        row(
            "step-started",
            "step:validate customer",
            1,
            "2026-12-02T09:00:00",
        ),
        job_attempt("database:7", 1, "succeeded", "2026-12-02T09:00:03"),
    ];

    derive::show_steps(&mut rows, &mut names);
    let parts: Vec<&str> = rows.iter().map(|row| row.part.as_str()).collect();
    assert_eq!(
        parts,
        [
            "step:[redacted 1]",
            "step:[redacted 2]",
            "step:validate customer",
            ""
        ]
    );
    let tries = derive::tries(RUN, &rows, false);
    assert!(
        tries
            .iter()
            .any(|observed| observed.name() == "[redacted 1]")
    );
    assert!(!format!("{tries:?}").contains("sk_live"));
}
