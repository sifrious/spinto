//! The run detail page: one run's journal, timeline and observed execution graph.
//!
//! `GET {path}/runs/{run}?entry=step:charge%20card` renders `Runs/Show`. The `entry` parameter
//! selects a journal entry so a link can point at one step; the page keeps it in the URL as the
//! selection changes. Open pages refresh with partial reloads of `detail` and `attempts`.

use laravel::http::{Query, StatusCode};
use laravel::inertia::{self, Page, props};
use laravel::routing::Params;
use laravel::workflow::RunId;
use serde::Serialize;

use super::list::{Outcome, ReadError};
use crate::config::SpintoConfig;
use crate::contracts::RunDetail;
use crate::workflows::Reader;

/// The longest `entry` parameter the page accepts. Entry names are step names chosen in code.
const MAX_ENTRY_LENGTH: usize = 512;

#[laravel::query]
pub struct RunQuery {
    entry: Option<String>,
}

/// Why the page has no run to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Missing {
    /// The URL's ID isn't a run ID, so the store was never asked.
    Malformed,
    /// The store has no run with this ID: it never existed, or it was pruned.
    Absent,
}

pub async fn show(
    Params(run): Params<String>,
    Query(query): Query<RunQuery>,
) -> laravel::Result<Page> {
    let poll_ms = laravel::config()
        .section::<SpintoConfig>()
        .poll_seconds
        .saturating_mul(1000);

    let Some(id) = canonical_run_id(&run) else {
        return Ok(missing(&run, Missing::Malformed, poll_ms));
    };

    let detail = match Reader::new().run(&id).await {
        Ok(Some(detail)) => detail,
        Ok(None) => return Ok(missing(&id, Missing::Absent, poll_ms)),
        Err(error) => {
            let reason = ReadError::new("the run", &error);

            return Ok(unreadable(&id, reason, error.status(), poll_ms));
        }
    };
    let detail = crate::checks::checked(detail).await?;

    let requested = query.entry.as_deref().and_then(entry_id);
    let selected = requested.filter(|entry| has_node(&detail, entry));
    let unknown_entry = match (&query.entry, &selected) {
        (Some(raw), None) => Some(truncate(raw)),
        _ => None,
    };

    // The run's job attempts, advances and step tries as Spinto observed them (SPEC R25, R32).
    // Open pages re-read them with `detail`.
    let tree_id = id.clone();
    let attempts = inertia::lazy(move || async move {
        Outcome::of_observations(
            "the run's job attempts",
            Reader::new().attempt_tree(&tree_id).await,
        )
    });

    Ok(inertia::render(
        "Runs/Show",
        props! {
            runId => id,
            detail,
            attempts => attempts,
            selected,
            unknownEntry => unknown_entry,
            missing => None::<Missing>,
            unreadable => None::<ReadError>,
            pollMs => poll_ms,
        },
    ))
}

fn unreadable(id: &str, reason: ReadError, status: StatusCode, poll_ms: u64) -> Page {
    inertia::render(
        "Runs/Show",
        props! {
            runId => id,
            detail => None::<RunDetail>,
            selected => None::<String>,
            unknownEntry => None::<String>,
            missing => None::<Missing>,
            unreadable => Some(reason),
            pollMs => poll_ms,
        },
    )
    .with_status(status)
}

fn missing(id: &str, reason: Missing, poll_ms: u64) -> Page {
    inertia::render(
        "Runs/Show",
        props! {
            runId => truncate(id),
            detail => None::<RunDetail>,
            selected => None::<String>,
            unknownEntry => None::<String>,
            missing => Some(reason),
            unreadable => None::<ReadError>,
            pollMs => poll_ms,
        },
    )
    .with_status(404)
}

/// The run ID in the store's own spelling, or `None` when `raw` isn't a hyphenated UUID.
///
/// The store keeps IDs as lowercase hyphenated text, so other spellings `Uuid` would accept,
/// such as braces or no hyphens, are refused rather than silently rewritten.
fn canonical_run_id(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let hyphenated = bytes.len() == 36
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        });

    if !hyphenated {
        return None;
    }

    raw.to_ascii_lowercase()
        .parse::<RunId>()
        .ok()
        .map(|id| id.to_string())
}

/// A graph node ID from the `entry` parameter: `kind:name`, such as `step:charge card`, or one of
/// `run:start`, `run:end` and `run:frontier`. Anything else selects nothing.
fn entry_id(raw: &str) -> Option<String> {
    if raw.len() > MAX_ENTRY_LENGTH || raw.chars().any(char::is_control) {
        return None;
    }

    let (kind, name) = raw.split_once(':')?;
    let kind_is_word = !kind.is_empty()
        && kind.len() <= 32
        && kind
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte == b'_');

    (kind_is_word && !name.is_empty()).then(|| raw.to_owned())
}

fn has_node(detail: &RunDetail, id: &str) -> bool {
    detail.graph.nodes.iter().any(|node| node.id == id)
}

/// Echo at most [`MAX_ENTRY_LENGTH`] bytes of what the URL asked for, cut on a character boundary.
fn truncate(raw: &str) -> String {
    let mut end = raw.len().min(MAX_ENTRY_LENGTH);

    while !raw.is_char_boundary(end) {
        end -= 1;
    }

    raw[..end].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_ids_must_be_hyphenated_uuids() {
        assert_eq!(
            canonical_run_id("01a234c7-65e3-7c96-8b40-f1ee6d1bd59e").as_deref(),
            Some("01a234c7-65e3-7c96-8b40-f1ee6d1bd59e")
        );
        assert_eq!(
            canonical_run_id("01A234C7-65E3-7C96-8B40-F1EE6D1BD59E").as_deref(),
            Some("01a234c7-65e3-7c96-8b40-f1ee6d1bd59e")
        );

        for raw in [
            "",
            "42",
            "01a234c765e37c968b40f1ee6d1bd59e",
            "{01a234c7-65e3-7c96-8b40-f1ee6d1bd59e}",
            "01a234c7-65e3-7c96-8b40-f1ee6d1bd59g",
            "01a234c7_65e3_7c96_8b40_f1ee6d1bd59e",
            "01a234c7-65e3-7c96-8b40-f1ee6d1bd59e ",
            "' or 1=1 --",
        ] {
            assert_eq!(canonical_run_id(raw), None, "{raw:?} should be refused");
        }
    }

    #[test]
    fn entry_ids_name_a_kind_and_an_entry() {
        assert_eq!(
            entry_id("step:charge card").as_deref(),
            Some("step:charge card")
        );
        assert_eq!(
            entry_id("wait:customers.3.approval").as_deref(),
            Some("wait:customers.3.approval")
        );
        assert_eq!(
            entry_id("inbox:token #2").as_deref(),
            Some("inbox:token #2")
        );
        assert_eq!(entry_id("run:frontier").as_deref(), Some("run:frontier"));
        assert_eq!(entry_id("step:a:b").as_deref(), Some("step:a:b"));

        for raw in [
            "",
            "step",
            "step:",
            ":name",
            "Step:name",
            "st ep:name",
            "step:a\nb",
        ] {
            assert_eq!(entry_id(raw), None, "{raw:?} should select nothing");
        }

        assert_eq!(
            entry_id(&format!("step:{}", "x".repeat(MAX_ENTRY_LENGTH))),
            None
        );
    }

    #[test]
    fn echoed_values_are_cut_on_a_character_boundary() {
        let long = "é".repeat(MAX_ENTRY_LENGTH);

        assert!(truncate(&long).len() <= MAX_ENTRY_LENGTH);
        assert!(truncate(&long).chars().all(|c| c == 'é'));
        assert_eq!(truncate("short"), "short");
    }

    #[test]
    fn an_unreadable_store_reaches_the_page_without_the_drivers_text() {
        let driver = laravel::Error::msg(
            "error returned from database: relation \"workflow_runs\" does not exist at character 15",
        );
        let props = serde_json::to_string(&ReadError::new("the run", &driver)).unwrap();

        assert!(props.contains("\"storeError\""));
        assert!(props.contains("Spinto couldn't read the run from the workflow store"));
        assert!(!props.contains("relation"), "{props}");
        assert!(!props.contains("character 15"), "{props}");

        let schema = ReadError::new(
            "the run",
            &laravel::Error::new(
                StatusCode::SERVICE_UNAVAILABLE,
                crate::workflows::ReaderError::Schema {
                    missing: vec!["workflow_steps.wake_at".into()],
                },
            ),
        );

        assert_eq!(schema.kind, "schema");
        assert_eq!(schema.missing, vec!["workflow_steps.wake_at".to_owned()]);
    }
}
