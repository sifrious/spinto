//! Spinto's observer: what the runtime doesn't keep, recorded as it happens, through public hooks
//! only.
//!
//! - `JobProcessed` and `JobFailed` listeners record `job-attempt` and `job-failed`.
//! - A `tracing` layer ([`layer`]) records `step-started`, `step-try` and `advance` from the
//!   runtime's `job`, `workflow` and `step` spans.
//! - `RunCompleted`, `RunFailed` and `RunCancelled` listeners record `run-ended`.
//! - A tick in each `queue:work` process records the worker's check-in.
//!
//! None of it replaces the host's trace exporter or reads the runtime's private state (C11), and
//! none of it can fail or slow a job (C12): see [`record`]. `docs/observations.md` describes the
//! tables, the retention prune and what the observer can't see.

pub mod derive;
mod layer;
mod prune;
mod read;
mod record;
pub mod rows;
mod store;

use std::sync::OnceLock;
use std::time::Duration;

use laravel::container::Registrar;
use laravel::context::Context;
use laravel::db::{self, values};
use laravel::event::Event;
use laravel::foundation::Host;
use laravel::queue::events::{JobFailed, JobProcessed};
use laravel::time::Timestamp;
use laravel::workflow::events::{RunCancelled, RunCompleted, RunFailed};

pub(crate) use self::read::{COARSE, observe};
pub use self::read::{JobFilters, Unreadable};
pub use self::record::{CAPACITY, flush, pending, record};
use self::rows::{JOB_ATTEMPT, JOB_FAILED, ObservationRow, RUN_ENDED, SIGHTINGS};
pub(crate) use self::store::TABLES as OBSERVATION_TABLES;
use crate::SpintoConfig;
use crate::workflows::redaction::{first_line, redact_text};

/// How often each process writes the observations it buffered.
pub const FLUSH_EVERY: Duration = Duration::from_secs(2);

/// How often each queue worker checks in. A worker is not seen once it misses two check-ins.
pub const CHECK_IN_EVERY: Duration = Duration::from_secs(30);

laravel::db::migrations!(fn migrations = "database/migrations");

/// Register the observer: Spinto's migrations, the listeners, the layer, the ticks and the
/// hourly prune.
pub(crate) fn register(app: &mut Registrar, _settings: &SpintoConfig) {
    app.migrations().add(migrations());
    app.logging()
        .layer(layer::layer::<tracing_subscriber::Registry>());

    let events = app.events();
    events.listen(|event: Event<JobProcessed>| async move {
        let job = &event.job;
        record(ObservationRow {
            outcome: Some(event.outcome.to_string()),
            duration_ms: Some(i64::try_from(event.duration.as_millis()).unwrap_or(i64::MAX)),
            queue: Some(job.queue.clone()),
            ..job_row(
                JOB_ATTEMPT,
                &job.connection,
                &job.id.to_string(),
                job.attempt,
                &job.name,
            )
        });
        flush_without_ticks().await;
    });
    events.listen(|event: Event<JobFailed>| async move {
        let job = &event.job;
        record(ObservationRow {
            outcome: Some("failed".into()),
            error_line: Some(error_line(&format!("{:#}", event.error))),
            queue: Some(job.queue.clone()),
            ..job_row(
                JOB_FAILED,
                &job.connection,
                &job.id.to_string(),
                job.attempt,
                &job.name,
            )
        });
        flush_without_ticks().await;
    });
    events.listen(|event: Event<RunCompleted>| async move {
        record(run_ended(
            &event.run_id.to_string(),
            &event.workflow,
            "completed",
            None,
        ));
        flush_without_ticks().await;
    });
    events.listen(|event: Event<RunFailed>| async move {
        let error = format!("{:#}", event.error);
        record(run_ended(
            &event.run_id.to_string(),
            &event.workflow,
            "failed",
            Some(&error),
        ));
        flush_without_ticks().await;
    });
    events.listen(|event: Event<RunCancelled>| async move {
        let reason = event.reason.as_deref();
        record(run_ended(
            &event.run_id.to_string(),
            &event.workflow,
            "cancelled",
            reason,
        ));
        flush_without_ticks().await;
    });

    app.ticks()
        .every(FLUSH_EVERY, || async {
            flush().await;
        })
        .name("spinto:observations")
        .run_on_shutdown();
    app.ticks()
        .every(CHECK_IN_EVERY, check_in)
        .name("spinto:check-in")
        .immediately()
        .when(Host::is_worker);
    app.schedule().command("spinto:prune").hourly();
}

/// A one-off command or a test runs no ticks, so the listeners write what they recorded at once.
async fn flush_without_ticks() {
    if laravel::foundation::host().is_none() {
        flush().await;
    }
}

fn job_row(kind: &str, connection: &str, id: &str, attempt: u32, name: &str) -> ObservationRow {
    ObservationRow {
        kind: kind.to_owned(),
        subject: format!("{connection}:{id}"),
        part: String::new(),
        attempt: i64::from(attempt),
        at: now(),
        job: None,
        job_attempt: None,
        name: name.to_owned(),
        outcome: None,
        duration_ms: None,
        error_line: None,
        queue: None,
        trace_id: current_trace_id(),
    }
}

fn run_ended(run: &str, workflow: &str, outcome: &str, error: Option<&str>) -> ObservationRow {
    ObservationRow {
        kind: RUN_ENDED.to_owned(),
        subject: run.to_owned(),
        part: String::new(),
        attempt: 0,
        at: now(),
        job: None,
        job_attempt: None,
        name: workflow.to_owned(),
        outcome: Some(outcome.to_owned()),
        duration_ms: None,
        error_line: error.map(error_line),
        queue: None,
        trace_id: current_trace_id(),
    }
}

/// An error's first line, with credentials redacted, as Observation stores it (C6).
pub(crate) fn error_line(error: &str) -> String {
    first_line(&redact_text(error))
}

/// The application's clock inside an application context, the system clock outside one.
pub(crate) fn now() -> Timestamp {
    if Context::current().is_some() {
        laravel::now().timestamp()
    } else {
        Timestamp::now()
    }
}

/// The current OpenTelemetry trace ID, when the host exports traces and the current span is part
/// of one. Spinto only reads the context; it never touches the host's tracer provider (C11).
pub(crate) fn current_trace_id() -> Option<String> {
    use opentelemetry::trace::TraceContextExt as _;

    let context = opentelemetry::Context::current();
    if context.is_telemetry_suppressed() {
        return None;
    }
    let span = context.span();
    let span_context = span.span_context();

    span_context
        .is_valid()
        .then(|| span_context.trace_id().to_string())
}

/// When this process first checked in.
static STARTED: OnceLock<Timestamp> = OnceLock::new();

/// This machine's hostname.
fn hostname() -> &'static str {
    static HOSTNAME: OnceLock<String> = OnceLock::new();
    HOSTNAME.get_or_init(|| whoami::hostname().unwrap_or_else(|_| "unknown".to_owned()))
}

/// Record that this queue worker is alive. A failure is logged and the next check-in tries again.
async fn check_in() {
    let Some(Host::Worker { connection, queues }) = laravel::foundation::host() else {
        return;
    };
    let now = laravel::now().timestamp();
    let started_at = *STARTED.get_or_init(|| now);
    let queues = serde_json::to_string(&queues).unwrap_or_else(|_| "[]".into());

    let written = db::table(SIGHTINGS)
        .upsert(
            values! {
                host: hostname(),
                pid: i64::from(std::process::id()),
                started_at: started_at,
                connection: connection.as_str(),
                queues: queues.as_str(),
                last_seen_at: now,
            },
            ["host", "pid", "started_at"],
            ["last_seen_at"],
        )
        .await;
    if let Err(error) = written {
        tracing::warn!(
            table = SIGHTINGS,
            error = %error,
            "Spinto couldn't record this worker's check-in. Run `migrate` if the table is missing; \
             the worker is unaffected."
        );
    }
}
