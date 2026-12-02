//! The sections Spinto's own observations make possible: queue workers (SPEC R26), job attempts
//! with their traces (SPEC R23, R30, R31) and one job's history (SPEC R23, R25). The runtime keeps
//! none of these; Spinto records them from the moment it is installed.

use laravel::http::Query;
use laravel::inertia::{self, Page, props};
use laravel::routing::Params;
use serde::Serialize;

use super::list::{self, Outcome, column};
use crate::config::SpintoConfig;
use crate::contracts::Known;
use crate::contracts::admin::{ColumnKind, EmptyState, Filter, FilterKind, FilterOption, Table};
use crate::contracts::evidence::ReadBound;
use crate::observations::JobFilters;
use crate::queues::{Queues, derive};
use crate::workflows::Reader;

/// The queue worker processes that checked in, seen or not seen, and the commands that reach them.
pub async fn workers() -> Page {
    let (settings, _) = list::settings();
    let read = Reader::new().workers().await;
    let actions = derive::worker_actions(read.as_ref().map_or(&[][..], |found| &found.workers[..]));
    let cloud = Queues::new()
        .platform("Queue workers and their charts")
        .cloud;

    let table = Table {
        resource: "workers".into(),
        columns: vec![
            column("host", "Process", ColumnKind::Text, None),
            column("liveness", "Status", ColumnKind::Status, None),
            column("lastSeenAt", "Last check-in", ColumnKind::Timestamp, None),
            column("queues", "Queues", ColumnKind::Text, Some("sm")),
            column("connection", "Connection", ColumnKind::Text, Some("md")),
            column("startedAt", "Started", ColumnKind::Timestamp, Some("lg")),
        ],
        filters: Vec::new(),
        empty_state: EmptyState {
            heading: "No worker has checked in".into(),
            body: "Each `queue:work` process checks in when it starts and every 30 seconds after, once Spinto is installed in the application it runs.".into(),
        },
        record_key: "pid".into(),
        record_url: String::new(),
    };

    inertia::render(
        "Workers/Index",
        props! {
            table => table,
            "pollSeconds" => settings.poll_seconds,
            workers => Outcome::of_observations("the workers", read),
            actions => actions,
            cloud => cloud,
        },
    )
}

/// The job attempts list's query string.
#[laravel::query]
pub struct AttemptsQuery {
    pub name: Option<String>,
    pub queue: Option<String>,
    pub outcome: Option<String>,
    pub range: Option<String>,
    pub cursor: Option<String>,
    pub per_page: Option<u32>,
}

/// Whether job attempts carry trace IDs, and whether those link anywhere (SPEC R30, R31).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tracing {
    /// The variable that gives the exporter an endpoint, or why traces don't leave the application.
    pub exporter: Known<String>,
    /// Whether `SPINTO_TRACE_URL` links each trace ID to a trace viewer.
    pub viewer: Known<String>,
}

fn tracing() -> Tracing {
    let viewer = laravel::config()
        .get::<SpintoConfig>()
        .and_then(|settings| settings.trace_url.clone())
        .filter(|url| !url.trim().is_empty());

    Tracing {
        exporter: Queues::new().tracing(),
        viewer: match viewer {
            Some(_) => Known::value(
                "SPINTO_TRACE_URL links each trace ID to your trace viewer.".to_owned(),
            ),
            None => Known::unsupported(
                "SPINTO_TRACE_URL isn't set, so trace IDs show without a link to a trace viewer",
            ),
        },
    }
}

const OUTCOMES: [&str; 7] = [
    "succeeded",
    "failed",
    "retrying",
    "released",
    "deleted",
    "debounced",
    "missing models",
];

/// Job attempts Spinto observed, newest first, each with its outcome, duration and trace.
pub async fn traces(Query(query): Query<AttemptsQuery>) -> Page {
    let (settings, base) = list::settings();
    let text = |value: Option<String>| {
        value
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    };
    let filters = JobFilters {
        name: text(query.name),
        queue: text(query.queue),
        outcome: text(query.outcome),
        range: text(query.range),
        cursor: text(query.cursor),
        per_page: query.per_page,
    };
    // Counts per name and outcome over the chosen range, for the filters' options. A failed read
    // leaves them without counts; the rows say why.
    let counts = Reader::new()
        .job_throughput(filters.range.as_deref().unwrap_or("all"))
        .await
        .ok();
    let option = |value: &str, label: &str, count: Option<u64>| FilterOption {
        value: value.into(),
        label: label.into(),
        count,
    };
    let mut names: Vec<FilterOption> = counts
        .iter()
        .flat_map(|counts| &counts.jobs)
        .map(|job| option(&job.name, &job.name, Some(job.attempts)))
        .collect();
    if let Some(name) = &filters.name
        && !names.iter().any(|option| &option.value == name)
    {
        names.push(option(name, name, None));
    }
    let filter_bounds: Vec<ReadBound> = counts
        .iter()
        .flat_map(|counts| &counts.bounds)
        .filter(|bound| bound.id == "jobNames")
        .cloned()
        .collect();
    let outcomes = OUTCOMES
        .iter()
        .map(|outcome| {
            let count = counts
                .as_ref()
                .map(|counts| counts.by_outcome.get(*outcome).copied().unwrap_or(0));
            option(outcome, &capitalized(outcome), count)
        })
        .collect();

    let table = Table {
        resource: "job-attempts".into(),
        columns: vec![
            column("name", "Job", ColumnKind::Text, None),
            column("outcome", "Outcome", ColumnKind::Status, None),
            column("trace", "Trace", ColumnKind::Text, Some("sm")),
            column("finishedAt", "Finished", ColumnKind::Timestamp, Some("sm")),
            column("durationMs", "Duration", ColumnKind::Duration, Some("md")),
            column("queue", "Queue", ColumnKind::Text, Some("lg")),
        ],
        filters: vec![
            Filter {
                key: "name".into(),
                label: "Job".into(),
                kind: FilterKind::Select,
                options: names,
                value: filters.name.clone(),
            },
            Filter {
                key: "outcome".into(),
                label: "Outcome".into(),
                kind: FilterKind::Select,
                options: outcomes,
                value: filters.outcome.clone(),
            },
            Filter {
                key: "range".into(),
                label: "Finished".into(),
                kind: FilterKind::Select,
                options: vec![
                    option("1h", "Last hour", None),
                    option("24h", "Last 24 hours", None),
                    option("7d", "Last 7 days", None),
                    option("30d", "Last 30 days", None),
                ],
                value: filters.range.clone(),
            },
        ],
        empty_state: EmptyState {
            heading: "No job attempts observed".into(),
            body: "Spinto records each job attempt a worker settles, from the moment it is installed in the worker's application.".into(),
        },
        record_key: "job".into(),
        record_url: format!("{base}/jobs/{{key}}"),
    };

    let read = filters.clone();
    let rows = inertia::lazy(move || async move {
        Outcome::of_observations("job attempts", Reader::new().job_attempts(&read).await)
    });

    inertia::render(
        "Traces/Index",
        props! {
            table => table,
            "pollSeconds" => settings.poll_seconds,
            tracing => tracing(),
            "filterBounds" => filter_bounds,
            rows => rows,
        },
    )
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + chars.as_str()
    })
}

/// The longest job key the page accepts: a connection name, a colon and a job ID.
const MAX_JOB_LENGTH: usize = 256;

/// One job's attempts, its final error and the runs it advanced. The key is `connection:job_id`; a
/// bare job ID, as a batch lists its members, is looked up on each configured connection.
pub async fn job(Params(job): Params<String>) -> Page {
    let (settings, _) = list::settings();
    let key = job.trim().to_owned();
    let history = if key.is_empty() || key.len() > MAX_JOB_LENGTH {
        Ok(None)
    } else {
        find(&key).await
    };

    inertia::render(
        "Jobs/Show",
        props! {
            job => key,
            "pollSeconds" => settings.poll_seconds,
            history => Outcome::of_observations("the job's history", history),
        },
    )
}

async fn find(key: &str) -> laravel::Result<Option<crate::contracts::observations::JobHistory>> {
    let reader = Reader::new();
    if key.contains(':') {
        return reader.job(key).await;
    }
    let connections: Vec<String> = laravel::config()
        .queue
        .connections
        .keys()
        .cloned()
        .collect();
    for connection in connections {
        if let Some(history) = reader.job(&format!("{connection}:{key}")).await? {
            return Ok(Some(history));
        }
    }

    Ok(None)
}
