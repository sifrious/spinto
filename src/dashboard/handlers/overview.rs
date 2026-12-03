use laravel::http::Query;
use laravel::inertia::{self, Page, props};
use serde::Serialize;

use super::list::{self, Outcome, column};
use crate::contracts::Overview;
use crate::contracts::admin::{ColumnKind, StatWidget, Tone};
use crate::workflows::Reader;

const DEFAULT_RANGE: &str = "24h";

#[laravel::query]
pub struct OverviewQuery {
    pub range: Option<String>,
}

/// The overview's numbers and the widgets that show them, read together so they agree.
#[derive(Debug, Clone, Serialize)]
pub struct OverviewData {
    pub overview: Overview,
    pub stats: Vec<StatWidget>,
}

/// Counts and durations from the store. The page paints at once; the counts follow as a deferred
/// prop, which the page's polling reloads on its own.
pub async fn show(Query(query): Query<OverviewQuery>) -> Page {
    let (settings, base) = list::settings();
    let range = list::range(query.range).unwrap_or_else(|| DEFAULT_RANGE.to_owned());

    let runs_table = list::runs_table(
        "runs",
        &base,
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
        ],
        Vec::new(),
        (
            "No runs yet",
            "Runs appear here once your application starts a workflow and the runtime records it.",
        ),
    );

    let failures_table = list::runs_table(
        "failures",
        &base,
        vec![
            column("id", "Run", ColumnKind::Identifier, None),
            column("workflow", "Workflow", ColumnKind::Text, None),
            column("failure", "Error", ColumnKind::Error, None),
            column("finishedAt", "Failed", ColumnKind::Timestamp, Some("sm")),
        ],
        Vec::new(),
        ("No failed runs", "No run created in this range has failed."),
    );

    let reader = Reader::new();
    let selected = range.clone();
    let overview = inertia::defer(move || async move {
        let result = reader
            .overview(&selected)
            .await
            .map(|overview| OverviewData {
                stats: stats(&overview, &base, &selected),
                overview,
            });

        Outcome::of("the overview", result)
    });

    inertia::render(
        "Overview",
        props! {
            range => range,
            ranges => list::range_options(),
            "pollSeconds" => settings.poll_seconds,
            "runsTable" => runs_table,
            "failuresTable" => failures_table,
            overview => overview,
        },
    )
}

/// The overview's stat cards: four counts of unfinished runs right now, whatever their age, and
/// three counts of runs created in the range, one for each way a run ends. Each says exactly what
/// it counts.
pub fn stats(overview: &Overview, base: &str, range: &str) -> Vec<StatWidget> {
    let active = |key: &str| Some(overview.active_by_activity.get(key).copied().unwrap_or(0));
    let created = |key: &str| Some(overview.created_by_status.get(key).copied().unwrap_or(0));
    let during = match range {
        "1h" => "in the last hour",
        "24h" => "in the last 24 hours",
        "7d" => "in the last 7 days",
        "30d" => "in the last 30 days",
        _ => "at any time",
    };
    let (failures, completed, cancelled) = if range == "all" {
        (
            format!("{base}/failures"),
            format!("{base}/runs?status=completed"),
            format!("{base}/runs?status=cancelled"),
        )
    } else {
        (
            format!("{base}/failures?range={range}"),
            format!("{base}/runs?status=completed&range={range}"),
            format!("{base}/runs?status=cancelled&range={range}"),
        )
    };

    let stat = |key: &str, label: &str, value, counts: String, tone, href: String| StatWidget {
        key: key.into(),
        label: label.into(),
        value,
        counts,
        tone,
        href: Some(href),
    };

    vec![
        stat(
            "running",
            "Running",
            active("running"),
            "Runs a worker is advancing right now, however long ago they started.".into(),
            Tone::Info,
            format!("{base}/runs?status=running"),
        ),
        stat(
            "awaitingResume",
            "Awaiting resume",
            active("awaitingResume"),
            "Runs suspended until something resumes them, such as an approval, right now.".into(),
            Tone::Info,
            format!("{base}/waiting"),
        ),
        stat(
            "sleeping",
            "Sleeping",
            active("sleeping"),
            "Runs suspended on a sleep right now, until their scheduled wake time.".into(),
            Tone::Info,
            format!("{base}/waiting"),
        ),
        stat(
            "retryScheduled",
            "Retry scheduled",
            active("retryScheduled"),
            "Runs with a failed step waiting out its backoff before another try, right now.".into(),
            Tone::Warning,
            format!("{base}/waiting"),
        ),
        stat(
            "failed",
            "Failed",
            created("failed"),
            format!("Runs created {during} whose status is failed."),
            Tone::Danger,
            failures,
        ),
        stat(
            "completed",
            "Completed",
            created("completed"),
            format!("Runs created {during} whose status is completed."),
            Tone::Success,
            completed,
        ),
        stat(
            "cancelled",
            "Cancelled",
            created("cancelled"),
            format!("Runs created {during} whose status is cancelled."),
            Tone::Neutral,
            cancelled,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::contracts::{DurationStats, Known};

    fn overview() -> Overview {
        Overview {
            range: "7d".into(),
            since: Known::unknown("not needed here"),
            created_by_status: BTreeMap::from([("failed".into(), 3), ("completed".into(), 40)]),
            active_by_activity: BTreeMap::from([("running".into(), 2), ("sleeping".into(), 5)]),
            retried_steps: 1,
            durations: DurationStats {
                count: 40,
                p50_ms: Known::value(1200),
                p95_ms: Known::value(18_000),
                max_ms: Known::value(123_000),
            },
            recent_failures: Vec::new(),
            recent_runs: Vec::new(),
            workflows: Vec::new(),
            aggregation: Vec::new(),
            bounds: Vec::new(),
        }
    }

    #[test]
    fn stats_count_what_the_store_reports_and_zero_for_the_rest() {
        let stats = stats(&overview(), "/spinto", "7d");
        let value = |key: &str| stats.iter().find(|stat| stat.key == key).unwrap().value;

        assert_eq!(value("running"), Some(2));
        assert_eq!(value("sleeping"), Some(5));
        assert_eq!(value("awaitingResume"), Some(0));
        assert_eq!(value("failed"), Some(3));
        assert_eq!(value("completed"), Some(40));
        assert_eq!(value("cancelled"), Some(0));
    }

    #[test]
    fn range_stats_link_to_the_same_range() {
        let stats = stats(&overview(), "/spinto", "7d");
        let href = |key: &str| {
            stats
                .iter()
                .find(|stat| stat.key == key)
                .unwrap()
                .href
                .clone()
                .unwrap()
        };

        assert_eq!(href("failed"), "/spinto/failures?range=7d");
        assert_eq!(href("completed"), "/spinto/runs?status=completed&range=7d");
        assert_eq!(href("cancelled"), "/spinto/runs?status=cancelled&range=7d");

        let all = super::stats(&overview(), "/spinto", "all");
        assert_eq!(
            all.iter()
                .find(|stat| stat.key == "failed")
                .unwrap()
                .href
                .as_deref(),
            Some("/spinto/failures")
        );
    }
}
