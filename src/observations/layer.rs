//! Spinto's `tracing` layer. It sees three spans the runtime opens and nothing else: the queue's
//! `job` span, the workflow's `workflow` span for one advance, and its `step` span for one try,
//! plus the runtime's warning when a step will be tried again, which carries the try's error.
//!
//! From them it records `step-started` when a step span opens, `step-try` when one closes, and
//! `advance` when a workflow span closes, each tied to the job attempt it ran in. A failed try's
//! warning comes after its span closes, so the layer keeps the failed try on its workflow span
//! until the warning arrives or the advance ends.
//!
//! Every callback is synchronous and does no I/O: it reads span fields, then calls
//! [`record`](super::record::record).

use laravel::time::Timestamp;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::filter::{LevelFilter, filter_fn};
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::{LookupSpan, SpanRef};

use super::record::record;
use super::rows::{ADVANCE, ObservationRow, STEP_STARTED, STEP_TRY};
use super::{current_trace_id, error_line, now};
use crate::workflows::derive::duration_ms;

/// The runtime's `tracing` targets, as `laravel::foundation::telemetry` names them.
const QUEUE_TARGET: &str = "laravel::queue";
const WORKFLOW_TARGET: &str = "laravel::workflow";

/// The message of the warning the runtime logs when a step failed and will be tried again.
const RETRY_WARNING: &str = "A workflow step failed, and will be tried again";

/// The layer, filtered so that it enables only the spans and the warning it reads: no other
/// callsite in the process gets enabled for it.
pub fn layer<S>() -> impl Layer<S> + Send + Sync + 'static
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    Observer.with_filter(filter_fn(watched).with_max_level_hint(LevelFilter::INFO))
}

fn watched(metadata: &Metadata<'_>) -> bool {
    match metadata.target() {
        QUEUE_TARGET => metadata.is_span() && metadata.name() == "job",
        WORKFLOW_TARGET if metadata.is_span() => {
            matches!(metadata.name(), "workflow" | "step")
        }
        WORKFLOW_TARGET => metadata.is_event() && *metadata.level() == Level::WARN,
        _ => false,
    }
}

struct Observer;

/// The span fields the layer reads, as text.
#[derive(Default)]
struct Fields {
    id: Option<String>,
    connection: Option<String>,
    attempt: Option<i64>,
    run: Option<String>,
    workflow: Option<String>,
    step: Option<String>,
    error: Option<String>,
    message: Option<String>,
    failed: bool,
}

impl Fields {
    fn set(&mut self, field: &Field, value: String) {
        match field.name() {
            "id" => self.id = Some(value),
            "connection" => self.connection = Some(value),
            "workflow.run" | "run" => self.run = Some(value),
            "workflow.name" | "workflow" => self.workflow = Some(value),
            "workflow.step" | "step" => self.step = Some(value),
            "error" => self.error = Some(value),
            "message" => self.message = Some(value),
            "otel.status_code" => self.failed = value == "error",
            "attempt" | "workflow.attempt" => self.attempt = value.parse().ok(),
            _ => {}
        }
    }
}

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.set(field, value.to_owned());
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.set(field, value.to_string());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.set(field, value.to_string());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.set(field, format!("{value:?}"));
    }
}

/// What the layer keeps on each span it watches.
struct Watched {
    fields: Fields,
    /// `connection:job_id` and the attempt of the job span this span runs in, or of the job span
    /// itself.
    job: Option<(String, i64)>,
    opened: Timestamp,
    trace_id: Option<String>,
    /// On a workflow span: failed tries waiting for the runtime's retry warning.
    failed_tries: Vec<ObservationRow>,
}

impl Watched {
    fn run(&self) -> String {
        self.fields.run.clone().unwrap_or_default()
    }

    fn workflow(&self) -> String {
        self.fields.workflow.clone().unwrap_or_default()
    }

    fn part(&self) -> String {
        format!("step:{}", self.fields.step.as_deref().unwrap_or_default())
    }

    fn row(&self, kind: &str, part: String, attempt: i64, at: Timestamp) -> ObservationRow {
        ObservationRow {
            kind: kind.to_owned(),
            subject: self.run(),
            part,
            attempt,
            at,
            job: self.job.as_ref().map(|(job, _)| job.clone()),
            job_attempt: self.job.as_ref().map(|(_, attempt)| *attempt),
            name: self.workflow(),
            outcome: None,
            duration_ms: None,
            error_line: None,
            queue: None,
            trace_id: self.trace_id.clone(),
        }
    }
}

/// The job attempt `span` runs in: its own, for a job span, or its nearest job span's.
fn enclosing_job<S>(span: &SpanRef<'_, S>) -> Option<(String, i64)>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    span.scope().skip(1).find_map(|ancestor| {
        ancestor
            .extensions()
            .get::<Watched>()
            .and_then(|watched| watched.job.clone())
    })
}

impl<S> Layer<S> for Observer
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let Some(span) = ctx.span(id) else { return };
        let mut fields = Fields::default();
        attrs.record(&mut fields);

        let job = if span.name() == "job" {
            match (&fields.connection, &fields.id) {
                (Some(connection), Some(job)) => {
                    Some((format!("{connection}:{job}"), fields.attempt.unwrap_or(0)))
                }
                _ => None,
            }
        } else {
            enclosing_job(&span)
        };
        let watched = Watched {
            fields,
            job,
            opened: now(),
            trace_id: current_trace_id(),
            failed_tries: Vec::new(),
        };
        if span.name() == "step" {
            let attempt = watched.fields.attempt.unwrap_or(0);
            record(watched.row(STEP_STARTED, watched.part(), attempt, watched.opened));
        }
        span.extensions_mut().insert(watched);
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: Context<'_, S>) {
        if let Some(span) = ctx.span(id)
            && let Some(watched) = span.extensions_mut().get_mut::<Watched>()
        {
            values.record(&mut watched.fields);
        }
    }

    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        let mut fields = Fields::default();
        event.record(&mut fields);
        if fields.message.as_deref() != Some(RETRY_WARNING) {
            return;
        }
        let Some(span) = ctx.event_span(event) else {
            return;
        };
        let part = format!("step:{}", fields.step.as_deref().unwrap_or_default());
        let mut extensions = span.extensions_mut();
        let Some(workflow) = extensions.get_mut::<Watched>() else {
            return;
        };
        let Some(index) = workflow
            .failed_tries
            .iter()
            .position(|row| row.part == part && Some(row.attempt) == fields.attempt)
        else {
            return;
        };
        let mut row = workflow.failed_tries.remove(index);
        row.outcome = Some("retrying".into());
        row.error_line = fields.error.as_deref().map(error_line);
        record(row);
    }

    fn on_close(&self, id: Id, ctx: Context<'_, S>) {
        let Some(span) = ctx.span(&id) else { return };
        let Some(mut watched) = span.extensions_mut().remove::<Watched>() else {
            return;
        };
        let at = now();

        match span.name() {
            "step" => {
                let attempt = watched.fields.attempt.unwrap_or(0);
                let mut row = watched.row(STEP_TRY, watched.part(), attempt, at);
                row.duration_ms = Some(duration_ms(watched.opened, at));
                if !watched.fields.failed {
                    row.outcome = Some("succeeded".into());
                    record(row);
                    return;
                }
                row.outcome = Some("failed".into());
                // Wait on the workflow span for the warning that says the try will be retried.
                let parent = span.parent().filter(|parent| parent.name() == "workflow");
                match parent {
                    Some(parent) => match parent.extensions_mut().get_mut::<Watched>() {
                        Some(workflow) => workflow.failed_tries.push(row),
                        None => record(row),
                    },
                    None => record(row),
                }
            }
            "workflow" => {
                // Failed tries no warning claimed failed for good.
                for row in watched.failed_tries.drain(..) {
                    record(row);
                }
                let mut row = watched.row(ADVANCE, String::new(), 0, at);
                row.duration_ms = Some(duration_ms(watched.opened, at));
                row.outcome = Some(
                    if watched.fields.failed {
                        "failed"
                    } else {
                        "succeeded"
                    }
                    .into(),
                );
                record(row);
            }
            _ => {}
        }
    }
}
