//! The verification page: each workflow with declared behaviors, and every behavior's result on its
//! newest finished runs (SPEC R40, R41). Results are evaluated when the page is read, by the same
//! function the run page uses, and never stored. A result never changes a run's status (STATE C8).

use laravel::inertia::{self, Page, props};

use super::list::Outcome;
use crate::checks;
use crate::contracts::RunFilters;
use crate::contracts::checks::WorkflowBehaviors;
use crate::workflows::Reader;

/// How many finished runs of each workflow the page evaluates.
pub const WINDOW: u32 = 25;

/// The statuses of a run that has finished.
const FINISHED: [&str; 3] = ["completed", "failed", "cancelled"];

pub async fn index() -> Page {
    let workflows = Outcome::of("finished runs", results().await);

    inertia::render(
        "Verification/Index",
        props! {
            window => WINDOW,
            workflows => workflows,
        },
    )
}

/// Each workflow's behaviors on its `WINDOW` newest finished runs, newest first.
async fn results() -> laravel::Result<Vec<WorkflowBehaviors>> {
    let declared = checks::declared().await?;
    let reader = Reader::new();
    let mut found = Vec::new();

    for (workflow, _) in checks::declared_workflows(&declared) {
        let mut finished = Vec::new();
        for status in FINISHED {
            let page = reader
                .runs(&RunFilters {
                    status: Some(status.into()),
                    workflow: Some(workflow.clone()),
                    per_page: Some(WINDOW),
                    ..RunFilters::default()
                })
                .await?;
            finished.extend(page.items);
        }
        // Run IDs are UUIDv7, so the greatest is the newest.
        finished.sort_by(|a, b| b.id.cmp(&a.id));
        finished.truncate(WINDOW as usize);

        let mut details = Vec::with_capacity(finished.len());
        for summary in &finished {
            if let Some(detail) = reader.run(&summary.id).await? {
                details.push(detail);
            }
        }
        found.push(checks::results(&declared, &workflow, &details));
    }

    Ok(found)
}
