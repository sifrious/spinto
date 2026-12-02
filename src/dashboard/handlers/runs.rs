use laravel::http::Query;
use laravel::inertia::{self, Page, props};

use super::list::{self, ListQuery, Outcome, column};
use crate::contracts::admin::{ColumnKind, Filter, Table};
use crate::workflows::Reader;

/// Every run in the store, newest first, filtered by the query string.
pub async fn index(Query(query): Query<ListQuery>) -> Page {
    let (settings, base) = list::settings();
    let filters = query.filters();
    let reader = Reader::new();
    let workflows = list::workflow_names(&reader).await;

    let table = table(
        &base,
        vec![
            list::search_filter(&filters),
            list::status_filter(&filters),
            list::workflow_filter(&filters, &workflows),
            list::range_filter(&filters),
        ],
    );

    let query = filters.clone();
    let rows = inertia::lazy(move || async move { Outcome::of("runs", reader.runs(&query).await) });

    inertia::render(
        "Runs/Index",
        props! {
            table => table,
            filters => filters,
            "pollSeconds" => settings.poll_seconds,
            rows => rows,
        },
    )
}

/// The runs table, with the filters the page offers. The report of this list uses it too.
pub fn table(base: &str, filters: Vec<Filter>) -> Table {
    list::runs_table(
        "runs",
        base,
        vec![
            column("id", "Run", ColumnKind::Identifier, None),
            column("workflow", "Workflow", ColumnKind::Text, None),
            column("status", "Status", ColumnKind::Status, None),
            column(
                "currentEntry",
                "Current entry",
                ColumnKind::Entry,
                Some("md"),
            ),
            column("tries", "Tries", ColumnKind::Count, Some("stacked")),
            column(
                "createdAt",
                "Started",
                ColumnKind::Timestamp,
                Some("stacked"),
            ),
            column(
                "lastActivityAt",
                "Last activity",
                ColumnKind::Timestamp,
                Some("stacked"),
            ),
            column("durationMs", "Duration", ColumnKind::Duration, Some("sm")),
            column("failure", "Failure", ColumnKind::Error, Some("lg")),
        ],
        filters,
        (
            "No runs yet",
            "Runs appear here once your application starts a workflow and the runtime records it.",
        ),
    )
}
