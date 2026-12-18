//! What queue records mean, decided by the pure functions in `spinto::queues::derive`, without a
//! database or a worker. `queues_postgres` checks the same records against real rows.

use std::collections::BTreeMap;

use laravel::config::Env;
use laravel::queue::QueueSizes;
use laravel::time::Timestamp;
use serde_json::json;
use spinto::SpintoConfig;
use spinto::contracts::queues::{
    BatchState, MemberStatus, PlatformKind, ProbeReason, ProbeState, SizeAccuracy,
};
use spinto::contracts::{CheckOutcome, Known, Source};
use spinto::queues::derive;
use spinto::queues::probes::Asked;
use spinto::queues::rows::{BatchRow, FailedRow, QueueTarget};
use spinto::workflows::PayloadPolicy;

fn at(text: &str) -> Timestamp {
    text.parse().expect("a timestamp")
}

fn target(connection: &str, driver: &str) -> QueueTarget {
    QueueTarget {
        connection: connection.into(),
        driver: driver.into(),
        queue: "default".into(),
        is_default: connection == "database",
    }
}

fn provenance(source: Source) -> spinto::contracts::Provenance {
    derive::provenance(
        source,
        "queue.failed".into(),
        None,
        Some("failed_jobs".into()),
        Some("id=1".into()),
        at("2026-12-01T12:00:00Z"),
    )
}

#[test]
fn an_exact_driver_counts_and_ages_its_oldest_pending_job() {
    let sizes = QueueSizes {
        pending: 3,
        delayed: 1,
        reserved: 2,
        oldest_pending: Some(at("2026-12-01T11:59:30Z")),
        approximate: false,
    };
    let depth = derive::depth(
        &target("database", "database"),
        Ok(Some(sizes)),
        at("2026-12-01T12:00:00Z"),
    );

    assert_eq!(depth.accuracy, Known::value(SizeAccuracy::Exact));
    assert_eq!(depth.pending, Known::value(3));
    assert_eq!(depth.delayed, Known::value(1));
    assert_eq!(depth.reserved, Known::value(2));
    assert_eq!(depth.oldest_pending_age_ms, Known::value(30_000));
    assert_eq!(depth.provenance.source, Source::RuntimeApi);
    assert_eq!(
        depth.provenance.key.as_deref(),
        Some("QueueManager::sizes(\"database\", \"default\")")
    );
}

#[test]
fn an_empty_exact_queue_has_no_oldest_job_rather_than_an_unknown_one() {
    let depth = derive::depth(
        &target("database", "database"),
        Ok(Some(QueueSizes::default())),
        at("2026-12-01T12:00:00Z"),
    );

    assert_eq!(depth.pending, Known::value(0));
    assert_eq!(depth.oldest_pending_at, Known::None);
    assert_eq!(depth.oldest_pending_age_ms, Known::None);
}

#[test]
fn an_estimating_driver_is_approximate_and_never_reports_an_oldest_job() {
    let sizes = QueueSizes {
        pending: 12,
        approximate: true,
        ..QueueSizes::default()
    };
    let depth = derive::depth(
        &target("sqs", "sqs"),
        Ok(Some(sizes)),
        at("2026-12-01T12:00:00Z"),
    );

    assert_eq!(depth.accuracy, Known::value(SizeAccuracy::Approximate));
    assert_eq!(depth.pending, Known::value(12));
    assert!(matches!(depth.oldest_pending_at, Known::Unsupported { .. }));
    assert!(matches!(
        depth.oldest_pending_age_ms,
        Known::Unsupported { .. }
    ));
}

#[test]
fn a_driver_that_reports_nothing_never_shows_zero() {
    let now = at("2026-12-01T12:00:00Z");
    // The runtime answers the sync and discard connections with zeros it made up.
    for driver in ["sync", "discard"] {
        let depth = derive::depth(
            &target(driver, driver),
            Ok(Some(QueueSizes::default())),
            now,
        );
        for count in [&depth.pending, &depth.delayed, &depth.reserved] {
            match count {
                Known::Unsupported { reason } => assert!(reason.contains("keeps no jobs")),
                other => panic!("{driver} shows {other:?}"),
            }
        }
    }

    let custom = derive::depth(&target("beanstalkd", "beanstalkd"), Ok(None), now);
    assert!(matches!(custom.accuracy, Known::Unsupported { .. }));
    assert!(matches!(custom.pending, Known::Unsupported { .. }));
    assert!(matches!(
        custom.oldest_pending_at,
        Known::Unsupported { .. }
    ));

    let unreachable = derive::depth(&target("redis", "redis"), Err(ProbeReason::TimedOut), now);
    match &unreachable.reserved {
        Known::Unknown { reason } => assert!(reason.contains("didn't answer within 2 seconds")),
        other => panic!("an unreachable driver shows {other:?}"),
    }

    let missing = derive::depth(
        &target("cloud", "cloud"),
        Err(ProbeReason::NotCompiled),
        now,
    );
    match &missing.reserved {
        Known::Unsupported { reason } => assert!(reason.contains("needs its `sqs` feature")),
        other => panic!("a driver that isn't compiled shows {other:?}"),
    }
}

#[test]
fn a_probe_says_whether_the_counts_are_the_drivers_answer_now() {
    let (then, now) = (at("2026-12-01T11:58:00Z"), at("2026-12-01T12:00:00Z"));
    let sizes = QueueSizes {
        pending: 5,
        oldest_pending: Some(at("2026-12-01T11:57:00Z")),
        ..QueueSizes::default()
    };
    let redis = target("redis", "redis");
    let answered = Asked {
        asked_at: Some(then),
        answered_at: Some(then),
        success: Some((then, Some(sizes))),
        failure: None,
        fresh: true,
    };
    let state = |asked: &Asked| derive::probe("redis", asked).state;

    assert_eq!(state(&Asked::default()), ProbeState::NotAsked);
    assert_eq!(state(&answered), ProbeState::Fresh);

    let stale = Asked {
        asked_at: Some(now),
        answered_at: None,
        failure: Some(ProbeReason::TimedOut),
        fresh: false,
        ..answered
    };
    let depth = derive::asked_depth(&redis, &stale, now);
    let probe = depth.probe.expect("a probe");
    assert_eq!(probe.state, ProbeState::Stale);
    assert_eq!(probe.last_success_at, Some(then));
    assert_eq!(probe.answered_at, None);
    assert_eq!(depth.pending, Known::value(5));
    // The oldest job's age is what it was when the driver answered. It may be gone by now.
    assert_eq!(depth.oldest_pending_age_ms, Known::value(60_000));
    assert_eq!(depth.provenance.read_at, then);

    let never = Asked {
        success: None,
        ..stale.clone()
    };
    let depth = derive::asked_depth(&redis, &never, now);
    assert_eq!(depth.probe.expect("a probe").state, ProbeState::Unavailable);
    assert!(matches!(depth.pending, Known::Unknown { .. }));

    // It once answered that it doesn't count, and now it fails. There are no counts to call stale.
    let uncounted = Asked {
        success: Some((then, None)),
        ..stale
    };
    let depth = derive::asked_depth(&redis, &uncounted, now);
    let probe = depth.probe.expect("a probe");
    assert_eq!(probe.state, ProbeState::Unavailable);
    assert_eq!(probe.reason, Some(ProbeReason::TimedOut));
    assert_eq!(probe.last_success_at, None);
    assert!(matches!(depth.pending, Known::Unknown { .. }));
}

#[test]
fn how_a_driver_counts_comes_from_its_kind_until_it_answers() {
    let asked = Asked::default();
    let accuracy =
        |driver: &str, asked: &Asked| derive::size_support(&target(driver, driver), asked).accuracy;

    assert_eq!(
        accuracy("database", &asked),
        Known::value(SizeAccuracy::Exact)
    );
    assert_eq!(
        accuracy("cloud", &asked),
        Known::value(SizeAccuracy::Approximate)
    );
    assert!(matches!(
        accuracy("sync", &asked),
        Known::Unsupported { .. }
    ));
    assert!(matches!(
        accuracy("beanstalkd", &asked),
        Known::Unknown { .. }
    ));

    let missing = Asked {
        failure: Some(ProbeReason::NotCompiled),
        ..asked
    };
    assert!(matches!(
        accuracy("redis", &missing),
        Known::Unsupported { .. }
    ));
}

fn failed_row(payload: &str) -> FailedRow {
    FailedRow {
        id: 7,
        job_id: "01a2351e-104c-73e6-8d3a-d0da2ddd3d6e".into(),
        connection: "database".into(),
        queue: "default".into(),
        payload: payload.into(),
        error: "the API refused password=hunter2\n  at import::run".into(),
        failed_at: at("2026-12-01T12:00:00Z"),
    }
}

#[test]
fn a_failed_job_never_shows_hidden_context_names_or_values() {
    let payload = json!({
        "version": 1,
        "id": "01a2351e-104c-73e6-8d3a-d0da2ddd3d6e",
        "job": "demo.import-contacts",
        "data": { "part": 2, "nested": { "hidden_context": { "deep_marker": "deep-value" } } },
        "context": { "import": "contacts-1", "api_key": "sk_live_logged_1234" },
        "hidden_context": { "import_signing_secret": "hidden-import-value-5c1e" },
        "dispatched_at": 1_796_187_492,
        "batch": "01a2351e-104c-7291-903b-66490fac79ed",
    });
    let job = derive::failed_job(
        &failed_row(&payload.to_string()),
        &PayloadPolicy::default(),
        provenance(Source::QueueStore),
    );
    let shown = serde_json::to_string(&job).expect("serializes");

    for hidden in [
        "hidden_context",
        "import_signing_secret",
        "hidden-import-value-5c1e",
        "deep_marker",
        "deep-value",
    ] {
        assert!(!shown.contains(hidden), "`{hidden}` leaves the reader");
    }
    // Logged context values stay out too; their names are listed.
    assert!(!shown.contains("contacts-1") && !shown.contains("sk_live_logged_1234"));
    assert_eq!(
        job.context_keys,
        Known::value(vec!["import".to_owned(), "api_key".to_owned()])
    );
    assert_eq!(job.name, Known::value("demo.import-contacts".to_owned()));
    assert_eq!(
        job.batch_id,
        Known::value("01a2351e-104c-7291-903b-66490fac79ed".to_owned())
    );
    assert_eq!(job.error.first_line, "the API refused password=[redacted]");
    assert!(!shown.contains("hunter2"));
    let cli: Vec<_> = job
        .actions
        .iter()
        .map(|action| (action.enabled, action.cli_equivalent.clone()))
        .collect();
    assert_eq!(
        cli,
        [
            (
                false,
                Some("queue:retry 01a2351e-104c-73e6-8d3a-d0da2ddd3d6e".into())
            ),
            (
                false,
                Some("queue:forget 01a2351e-104c-73e6-8d3a-d0da2ddd3d6e".into())
            ),
        ]
    );
}

#[test]
fn a_failed_job_is_named_by_its_display_name_first() {
    let payload = json!({
        "job": "laravel.workflow.advance.v1",
        "display_name": "workflow customers.onboard",
        "data": {},
    });
    let job = derive::failed_job(
        &failed_row(&payload.to_string()),
        &PayloadPolicy::default(),
        provenance(Source::QueueStore),
    );

    assert_eq!(
        job.name,
        Known::value("workflow customers.onboard".to_owned())
    );
    assert_eq!(job.batch_id, Known::None);
    assert_eq!(job.context_keys, Known::value(Vec::new()));
}

#[test]
fn a_payload_that_isnt_json_is_never_shown() {
    let job = derive::failed_job(
        &failed_row("hidden_context=hidden-import-value-5c1e"),
        &PayloadPolicy::default(),
        provenance(Source::QueueStore),
    );
    let shown = serde_json::to_string(&job).expect("serializes");

    assert!(matches!(job.payload, Known::Unknown { .. }));
    assert!(matches!(job.name, Known::Unknown { .. }));
    assert!(!shown.contains("hidden-import-value-5c1e"));
}

#[test]
fn removing_hidden_context_reaches_every_depth() {
    let mut value = json!([{ "hidden_context": 1, "a": { "hidden_context": 2, "b": 3 } }]);
    derive::without_hidden_context(&mut value);

    assert_eq!(value, json!([{ "a": { "b": 3 } }]));
}

fn batch_row(pending: i64, failed: i64, cancelled: bool, finished: bool) -> BatchRow {
    BatchRow {
        id: "01a2351e-104c-7291-903b-66490fac79ed".into(),
        name: Some("Import contacts".into()),
        total_jobs: 4,
        pending_jobs: pending,
        failed_jobs: failed,
        options: if cancelled {
            "{}".into()
        } else {
            r#"{"allow_failures":true}"#.into()
        },
        created_at: at("2026-12-01T12:00:00Z"),
        cancelled_at: cancelled.then(|| at("2026-12-01T12:00:05Z")),
        finished_at: finished.then(|| at("2026-12-01T12:00:09Z")),
    }
}

#[test]
fn a_batch_reads_its_counts_state_and_options() {
    let summary = derive::batch_summary(
        &batch_row(1, 1, false, true),
        provenance(Source::QueueStore),
    );

    assert_eq!(summary.state, BatchState::Finished);
    // The runtime's row says 1 pending: its failed job counts as pending until a retry succeeds.
    assert_eq!(
        (
            summary.pending_jobs,
            summary.failed_jobs,
            summary.processed_jobs
        ),
        (0, 1, 3),
        "a finished batch has nothing still to run"
    );
    let running = derive::batch_summary(
        &batch_row(3, 1, false, false),
        provenance(Source::QueueStore),
    );
    assert_eq!(
        (
            running.pending_jobs,
            running.failed_jobs,
            running.processed_jobs
        ),
        (2, 1, 1)
    );
    assert_eq!(summary.allow_failures, Known::value(true));
    assert_eq!(
        derive::batch_summary(
            &batch_row(4, 0, true, false),
            provenance(Source::QueueStore)
        )
        .allow_failures,
        Known::value(false),
        "the runtime leaves `allow_failures` out when it's false"
    );
    assert_eq!(
        derive::batch_state(
            Some(at("2026-12-01T12:00:05Z")),
            Some(at("2026-12-01T12:00:09Z"))
        ),
        BatchState::Cancelled
    );
    assert_eq!(derive::batch_state(None, None), BatchState::InProgress);
    assert_eq!(
        derive::member("j".into(), "skipped".into()).status,
        MemberStatus::Skipped
    );
    assert_eq!(
        derive::member("j".into(), "paused".into()).status,
        MemberStatus::Unrecognized
    );
}

#[test]
fn a_batch_offers_only_the_commands_that_apply() {
    let cli = |pending, failed, cancelled, finished| -> Vec<String> {
        let summary = derive::batch_summary(
            &batch_row(pending, failed, cancelled, finished),
            provenance(Source::QueueStore),
        );
        derive::batch_actions(&summary)
            .into_iter()
            .inspect(|action| assert!(!action.enabled, "Spinto is read-only"))
            .filter_map(|action| action.cli_equivalent)
            .collect()
    };

    assert_eq!(
        cli(1, 1, false, true),
        [
            "queue:retry-batch 01a2351e-104c-7291-903b-66490fac79ed",
            "queue:prune-batches --hours=24"
        ]
    );
    assert_eq!(
        cli(3, 1, true, false),
        ["queue:prune-batches --cancelled=24"],
        "`queue:retry-batch` refuses a cancelled batch"
    );
    assert!(cli(4, 0, false, false).is_empty());
}

#[test]
fn the_runtime_agreement_check_compares_every_count_and_time() {
    let summary = derive::batch_summary(
        &batch_row(1, 1, false, true),
        provenance(Source::QueueStore),
    );
    let same = derive::RuntimeBatch {
        name: Some("Import contacts".into()),
        total_jobs: 4,
        pending_jobs: 1,
        failed_jobs: 1,
        processed_jobs: 3,
        created_at: at("2026-12-01T12:00:00Z"),
        cancelled_at: None,
        finished_at: Some(at("2026-12-01T12:00:09Z")),
    };
    let check = derive::batch_agreement(&summary, &Ok(Some(same.clone())));
    assert_eq!(check.outcome, CheckOutcome::Pass, "{}", check.detail);
    assert_eq!(check.source, Source::RuntimeApi);

    let moved_on = derive::RuntimeBatch {
        pending_jobs: 0,
        failed_jobs: 0,
        processed_jobs: 4,
        ..same
    };
    let check = derive::batch_agreement(&summary, &Ok(Some(moved_on)));
    assert_eq!(check.outcome, CheckOutcome::Fail);
    assert!(
        check
            .detail
            .contains("pending jobs, failed included: Spinto read 1, the runtime 0")
    );

    assert_eq!(
        derive::batch_agreement(&summary, &Ok(None)).outcome,
        CheckOutcome::Fail
    );
    assert_eq!(
        derive::batch_agreement(&summary, &Err("the table is gone".into())).outcome,
        CheckOutcome::Blocked
    );
}

#[test]
fn the_members_check_holds_the_counts_to_the_member_rows() {
    let summary = derive::batch_summary(
        &batch_row(1, 1, false, true),
        provenance(Source::QueueStore),
    );
    let members = |pairs: &[(&str, u64)]| -> BTreeMap<String, u64> {
        pairs
            .iter()
            .map(|(status, count)| ((*status).to_owned(), *count))
            .collect()
    };

    let check = derive::members_agreement(&summary, &members(&[("succeeded", 3), ("failed", 1)]));
    assert_eq!(check.outcome, CheckOutcome::Pass, "{}", check.detail);

    let check = derive::members_agreement(&summary, &members(&[("succeeded", 2), ("failed", 1)]));
    assert_eq!(check.outcome, CheckOutcome::Fail);
    assert!(check.detail.contains("3 member rows, 4 total jobs"));
}

#[test]
fn the_platform_comes_from_the_signals_laravel_cloud_sets() {
    let link = derive::cloud_link(None, "Queues");
    assert_eq!(link.url, derive::CLOUD_DASHBOARD);
    assert!(!link.configured);

    let self_hosted = derive::platform(false, false, link.clone());
    assert_eq!(self_hosted.kind, PlatformKind::SelfHosted);
    assert!(matches!(self_hosted.cloud, Known::Unsupported { .. }));

    let configured = derive::cloud_link(
        Some("https://cloud.laravel.com/acme/shop/production"),
        "Queues",
    );
    let cloud = derive::platform(true, true, configured.clone());
    assert_eq!(cloud.kind, PlatformKind::LaravelCloud);
    assert_eq!(cloud.signals.len(), 2);
    assert_eq!(cloud.cloud, Known::value(configured));
}

#[test]
fn tracing_is_configured_only_by_an_exporter_endpoint() {
    let read = |vars: &[(&str, &str)]| {
        SpintoConfig::from_env(&Env::from_iter(vars.iter().copied())).trace_exporter
    };

    assert_eq!(read(&[]), None);
    assert_eq!(
        read(&[("OTEL_EXPORTER_OTLP_ENDPOINT", "http://localhost:4318")]).as_deref(),
        Some("OTEL_EXPORTER_OTLP_ENDPOINT")
    );
    assert_eq!(
        read(&[
            ("OTEL_EXPORTER_OTLP_ENDPOINT", "http://localhost:4318"),
            (
                "OTEL_EXPORTER_OTLP_TRACES_ENDPOINT",
                "http://localhost:4318/v1/traces"
            ),
        ])
        .as_deref(),
        Some("OTEL_EXPORTER_OTLP_TRACES_ENDPOINT")
    );
    assert_eq!(
        read(&[
            ("OTEL_EXPORTER_OTLP_ENDPOINT", "http://localhost:4318"),
            ("OTEL_SDK_DISABLED", "true"),
        ]),
        None
    );
    assert_eq!(
        read(&[
            ("OTEL_EXPORTER_OTLP_ENDPOINT", "http://localhost:4318"),
            ("OTEL_TRACES_EXPORTER", "none"),
        ]),
        None
    );

    assert!(matches!(derive::tracing(None), Known::Unsupported { .. }));
    assert!(matches!(
        derive::tracing(Some("OTEL_EXPORTER_OTLP_ENDPOINT")),
        Known::Value { .. }
    ));
}

#[test]
fn a_cloud_url_must_be_https() {
    let config = |url: &str| SpintoConfig {
        cloud_url: Some(url.into()),
        ..SpintoConfig::default()
    };

    assert!(
        config("https://cloud.laravel.com/acme/shop/production")
            .problems()
            .is_empty()
    );
    assert!(config("javascript:alert(1)").problems()[0].contains("SPINTO_CLOUD_URL"));
}

#[test]
fn worker_commands_reach_every_queue_and_each_queue_a_worker_works() {
    use spinto::contracts::observations::{Worker, WorkerLiveness};

    let worker = |connection: &str, queues: &[&str]| Worker {
        host: "web-1".into(),
        pid: 1,
        started_at: "2026-12-02T10:00:00Z".parse().unwrap(),
        connection: connection.into(),
        queues: queues.iter().map(|queue| (*queue).to_owned()).collect(),
        last_seen_at: "2026-12-02T10:00:30Z".parse().unwrap(),
        liveness: WorkerLiveness::Seen,
        not_seen_after: "2026-12-02T10:01:30Z".parse().unwrap(),
        source: Source::Observation,
    };
    let actions = derive::worker_actions(&[
        worker("database", &["high", "default"]),
        worker("database", &["default"]),
        worker("redis", &["default"]),
    ]);
    let commands: Vec<&str> = actions
        .iter()
        .map(|action| action.cli_equivalent.as_deref().unwrap())
        .collect();

    assert_eq!(
        commands,
        [
            "queue:restart",
            "queue:pause --all",
            "queue:continue --all",
            "queue:pause database:high",
            "queue:continue database:high",
            "queue:pause database:default",
            "queue:continue database:default",
            "queue:pause redis:default",
            "queue:continue redis:default",
        ]
    );
    assert!(actions.iter().all(|action| !action.enabled));
    assert_eq!(derive::worker_actions(&[]).len(), 3);
}
