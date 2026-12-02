//! The Queues section: each connection's queue depth, failed jobs, and batches (SPEC R20–R22).
//! Every page reads what the queue runtime keeps through `crate::queues::Queues`, and changes
//! nothing: each action arrives as its command.

use laravel::http::Query;
use laravel::inertia::{self, Page, props};
use laravel::routing::Params;

use super::list::{self, Outcome, column};
use crate::contracts::admin::{ColumnKind, EmptyState, Filter, FilterKind, FilterOption, Table};
use crate::contracts::queues::{BatchFilters, FailedJobFilters};
use crate::queues::Queues;

/// Each configured connection's own queue, with the driver's counts at read time. Open pages
/// re-read the counts with partial reloads of `rows`.
pub async fn index() -> Page {
    let (settings, _) = list::settings();

    let table = depth_table();

    let rows = inertia::lazy(|| async { Queues::new().depths().await });

    inertia::render(
        "Queues/Index",
        props! {
            table => table,
            "pollSeconds" => settings.poll_seconds,
            rows => rows,
        },
    )
}

/// The failed jobs list's query string. Lenient, as the runs list's is.
#[laravel::query]
pub struct FailedJobsQuery {
    pub connection: Option<String>,
    pub queue: Option<String>,
    pub cursor: Option<String>,
    pub per_page: Option<u32>,
}

/// Jobs that failed for good, newest first, from the failed jobs table, and where Laravel Cloud
/// keeps the managed queues' failed jobs instead.
pub async fn failed_jobs(Query(query): Query<FailedJobsQuery>) -> Page {
    let (settings, base) = list::settings();
    let filters = FailedJobFilters {
        connection: text(query.connection),
        queue: text(query.queue),
        cursor: text(query.cursor),
        per_page: query.per_page,
    };
    let connections: Vec<String> = laravel::config()
        .queue
        .connections
        .keys()
        .cloned()
        .collect();

    let table = failed_jobs_table(
        &base,
        vec![
            Filter {
                key: "connection".into(),
                label: "Connection".into(),
                kind: FilterKind::Select,
                options: connections
                    .iter()
                    .map(|name| FilterOption {
                        value: name.clone(),
                        label: name.clone(),
                        count: None,
                    })
                    .collect(),
                value: filters.connection.clone(),
            },
            Filter {
                key: "queue".into(),
                label: "Queue".into(),
                kind: FilterKind::Search,
                options: Vec::new(),
                value: filters.queue.clone(),
            },
        ],
    );

    let read = filters.clone();
    let jobs = inertia::lazy(move || async move {
        Outcome::of_queue("failed jobs", Queues::new().failed_jobs(&read).await)
    });

    inertia::render(
        "FailedJobs/Index",
        props! {
            table => table,
            "pollSeconds" => settings.poll_seconds,
            jobs => jobs,
        },
    )
}

/// One failed job, found by its row's `id`. The list's own read finds it: the page that starts
/// just after the ID, one row long.
pub async fn failed_job(Params(id): Params<String>) -> Page {
    let job = match id.trim().parse::<i64>() {
        Ok(row) if row > 0 => {
            let filters = FailedJobFilters {
                connection: None,
                queue: None,
                cursor: Some((row + 1).to_string()),
                per_page: Some(1),
            };
            let read = Queues::new().failed_jobs(&filters).await.map(|jobs| {
                jobs.page
                    .as_value()
                    .and_then(|page| page.items.iter().find(|job| job.id == row).cloned())
            });

            Outcome::of_queue("the failed job", read)
        }
        _ => Outcome::Ok { value: None },
    };

    inertia::render(
        "FailedJobs/Show",
        props! {
            id => id,
            job => job,
        },
    )
}

/// The batch list's query string.
#[laravel::query]
pub struct BatchesQuery {
    pub cursor: Option<String>,
    pub per_page: Option<u32>,
}

/// Batches, newest first, each with its state and counts.
pub async fn batches(Query(query): Query<BatchesQuery>) -> Page {
    let (settings, base) = list::settings();
    let filters = BatchFilters {
        cursor: text(query.cursor),
        per_page: query.per_page,
    };

    let table = batches_table(&base);

    let read = filters.clone();
    let rows = inertia::lazy(move || async move {
        Outcome::of_queue("batches", Queues::new().batches(&read).await)
    });

    inertia::render(
        "Batches/Index",
        props! {
            table => table,
            filters => filters,
            "pollSeconds" => settings.poll_seconds,
            rows => rows,
        },
    )
}

/// One batch with its members and the checks against the runtime's own reading of it. Open pages
/// re-read an unfinished batch with partial reloads of `detail`.
pub async fn batch(Params(id): Params<String>) -> Page {
    let (settings, _) = list::settings();
    let read = id.clone();
    let detail = inertia::lazy(move || async move {
        Outcome::of_queue("the batch", Queues::new().batch(&read).await)
    });

    inertia::render(
        "Batches/Show",
        props! {
            id => id,
            "pollSeconds" => settings.poll_seconds,
            detail => detail,
        },
    )
}

/// The queues table. The queues report uses it too.
pub fn depth_table() -> Table {
    Table {
        resource: "queues".into(),
        columns: vec![
            column("queue", "Queue", ColumnKind::Text, None),
            column("pending", "Pending", ColumnKind::Count, None),
            column("delayed", "Delayed", ColumnKind::Count, Some("sm")),
            column("reserved", "Reserved", ColumnKind::Count, Some("sm")),
            column(
                "oldestPendingAgeMs",
                "Oldest pending",
                ColumnKind::Duration,
                Some("md"),
            ),
            column("accuracy", "Counts", ColumnKind::Text, Some("sm")),
        ],
        filters: Vec::new(),
        empty_state: EmptyState {
            heading: "No queue connections".into(),
            body: "`config.queue.connections` defines no connection to count.".into(),
        },
        record_key: "connection".into(),
        record_url: String::new(),
    }
}

/// The failed jobs table, with the filters the page offers. The queues report uses it too.
pub fn failed_jobs_table(base: &str, filters: Vec<Filter>) -> Table {
    Table {
        resource: "failed-jobs".into(),
        columns: vec![
            column("name", "Job", ColumnKind::Text, None),
            column("error", "Error", ColumnKind::Error, None),
            column("queue", "Queue", ColumnKind::Text, Some("md")),
            column("failedAt", "Failed", ColumnKind::Timestamp, Some("sm")),
            column("jobId", "Job ID", ColumnKind::Identifier, Some("lg")),
        ],
        filters,
        empty_state: EmptyState {
            heading: "No failed jobs".into(),
            body: "No job in the failed jobs table: none has failed for good, or they were retried or forgotten.".into(),
        },
        record_key: "id".into(),
        record_url: format!("{base}/failed-jobs/{{key}}"),
    }
}

/// The batches table. The queues report uses it too.
pub fn batches_table(base: &str) -> Table {
    Table {
        resource: "batches".into(),
        columns: vec![
            column("name", "Batch", ColumnKind::Text, None),
            column("state", "State", ColumnKind::Status, None),
            column("progress", "Jobs", ColumnKind::Text, Some("sm")),
            column("createdAt", "Created", ColumnKind::Timestamp, Some("md")),
            column("finishedAt", "Finished", ColumnKind::Timestamp, Some("lg")),
        ],
        filters: Vec::new(),
        empty_state: EmptyState {
            heading: "No batches".into(),
            body: "A batch appears here once your application dispatches one.".into(),
        },
        record_key: "id".into(),
        record_url: format!("{base}/batches/{{key}}"),
    }
}

fn text(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}
