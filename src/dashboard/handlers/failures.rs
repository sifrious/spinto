use laravel::http::Query;
use laravel::inertia::{self, Page, props};

use super::list::{self, ListQuery, Outcome, column};
use crate::contracts::admin::{ColumnKind, Filter, Table};
use crate::workflows::Reader;

/// Runs whose status is failed, newest first.
pub async fn index(Query(query): Query<ListQuery>) -> Page {
    let (settings, base) = list::settings();
    let filters = query.filters();
    let reader = Reader::new();
    let workflows = list::workflow_names(&reader).await;

    let table = table(
        &base,
        vec![
            list::search_filter(&filters),
            list::workflow_filter(&filters, &workflows),
            list::range_filter(&filters),
        ],
    );

    let query = filters.clone();
    let rows =
        inertia::lazy(
            move || async move { Outcome::of("failed runs", reader.failures(&query).await) },
        );

    inertia::render(
        "Failures/Index",
        props! {
            table => table,
            filters => filters,
            "pollSeconds" => settings.poll_seconds,
            rows => rows,
        },
    )
}

/// The failed runs table, with the filters the page offers. The report of this list uses it too.
pub fn table(base: &str, filters: Vec<Filter>) -> Table {
    list::runs_table(
        "failures",
        base,
        vec![
            column("id", "Run", ColumnKind::Identifier, None),
            column("workflow", "Workflow", ColumnKind::Text, None),
            column("failure", "Error", ColumnKind::Error, None),
            column("currentEntry", "Failed in", ColumnKind::Entry, Some("md")),
            column("tries", "Tries", ColumnKind::Count, Some("stacked")),
            column(
                "createdAt",
                "Started",
                ColumnKind::Timestamp,
                Some("stacked"),
            ),
            column("finishedAt", "Failed", ColumnKind::Timestamp, Some("sm")),
        ],
        filters,
        ("No failed runs", "No run in the workflow store has failed."),
    )
}
