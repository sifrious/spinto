use laravel::http::Query;
use laravel::inertia::{self, Page, props};

use super::list::{self, ListQuery, Outcome, column};
use crate::contracts::admin::{ColumnKind, Filter, Table};
use crate::workflows::Reader;

/// Unfinished runs no worker holds, and what each one waits for.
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
            move || async move { Outcome::of("waiting runs", reader.waiting(&query).await) },
        );

    inertia::render(
        "Waiting/Index",
        props! {
            table => table,
            filters => filters,
            "pollSeconds" => settings.poll_seconds,
            rows => rows,
        },
    )
}

/// The waiting runs table, with the filters the page offers. The report of this list uses it too.
pub fn table(base: &str, filters: Vec<Filter>) -> Table {
    list::runs_table(
        "waiting",
        base,
        vec![
            column("id", "Run", ColumnKind::Identifier, None),
            column("workflow", "Workflow", ColumnKind::Text, None),
            column("status", "Status", ColumnKind::Status, None),
            // The page draws this cell from the run's activity, tokens and wake time.
            column("waitingFor", "Waiting for", ColumnKind::Text, None),
            column(
                "lastActivityAt",
                "Last activity",
                ColumnKind::Timestamp,
                Some("md"),
            ),
        ],
        filters,
        (
            "Nothing is waiting",
            "No run is sleeping, waiting for a resume, or waiting to try a failed step again.",
        ),
    )
}
