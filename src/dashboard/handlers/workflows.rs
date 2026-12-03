use laravel::inertia::{self, Page, props};
use serde::Serialize;

use super::list::{self, Outcome, column};
use crate::contracts::WorkflowDefinition;
use crate::contracts::admin::{ColumnKind, EmptyState, Table};
use crate::contracts::evidence::ReadBound;
use crate::workflows::Reader;

/// The workflows, and what a limit left out of them.
#[derive(Serialize)]
struct Rows {
    items: Vec<WorkflowDefinition>,
    bounds: Vec<ReadBound>,
}

/// Each workflow name the store has runs of, with its runs by status and the steps they reached.
pub async fn index() -> Page {
    let (settings, base) = list::settings();
    let reader = Reader::new();

    let table = Table {
        resource: "workflows".into(),
        columns: vec![
            column("name", "Workflow", ColumnKind::Text, None),
            column("runs", "Runs", ColumnKind::Count, None),
            // The page draws these two cells: counts by status, and step names.
            column("byStatus", "By status", ColumnKind::Text, Some("sm")),
            column(
                "observedEntries",
                "Steps observed in runs",
                ColumnKind::Text,
                Some("md"),
            ),
            column("firstSeen", "First run", ColumnKind::Timestamp, Some("lg")),
            column("lastSeen", "Latest run", ColumnKind::Timestamp, Some("sm")),
        ],
        filters: Vec::new(),
        empty_state: EmptyState {
            heading: "No workflows yet".into(),
            body: "A workflow appears here once the store has a run of it.".into(),
        },
        record_key: "name".into(),
        record_url: format!("{base}/runs?workflow={{key}}"),
    };

    let rows = inertia::lazy(move || async move {
        let read = reader.bounded_definitions().await;
        Outcome::of(
            "workflows",
            read.map(|(items, bounds)| Rows { items, bounds }),
        )
    });

    inertia::render(
        "Workflows/Index",
        props! {
            table => table,
            "pollSeconds" => settings.poll_seconds,
            rows => rows,
        },
    )
}
