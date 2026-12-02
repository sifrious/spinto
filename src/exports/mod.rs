//! Reports: what an export holds, decided without I/O (SPEC R80–R83, C13).
//!
//! The dashboard's export handler reads through the same readers its pages use, then hands the
//! records to these functions: which sections the report includes and why the others are left
//! out, payloads cut unless the export includes them and the policy allows them, the counts of a
//! list report, and where the records came from. Each is pure, so the JSON download and the
//! printable page get the same report from the same read.

use std::collections::BTreeMap;

use laravel::time::Timestamp;
use serde_json::Value;

use crate::contracts::exports::{ReportKind, ReportRecords, ReportSection, RunCounts};
use crate::contracts::queues::FailedJobs;
use crate::contracts::{Entry, Known, Paginated, Provenance, RunSummary};

/// One section a report can include.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionSpec {
    pub key: &'static str,
    pub label: &'static str,
    /// Whether an export includes it when it doesn't say.
    pub default: bool,
}

const fn spec(key: &'static str, label: &'static str, default: bool) -> SectionSpec {
    SectionSpec {
        key,
        label,
        default,
    }
}

/// The section that holds payloads. It is off unless an export asks for it, and refused when
/// `SPINTO_PAYLOADS=hidden` (C13).
pub const PAYLOADS: &str = "payloads";

pub const RUN_SECTIONS: [SectionSpec; 7] = [
    spec("graph", "Execution graph", true),
    spec("timeline", "Timeline", true),
    spec("entries", "Journal", true),
    spec("attempts", "Attempt tree", true),
    spec("waits", "Waits", true),
    spec("checks", "Checks", true),
    spec(PAYLOADS, "Payloads", false),
];

pub const LIST_SECTIONS: [SectionSpec; 2] =
    [spec("summary", "Summary", true), spec("runs", "Runs", true)];

pub const QUEUE_SECTIONS: [SectionSpec; 4] = [
    spec("queues", "Queue depth", true),
    spec("failedJobs", "Failed jobs", true),
    spec("batches", "Batches", true),
    spec(PAYLOADS, "Failed job payloads", false),
];

pub const ENVIRONMENT_SECTIONS: [SectionSpec; 1] = [spec("capabilities", "Capabilities", true)];

/// The sections a report of this kind can include, in the order it shows them.
pub const fn sections(kind: ReportKind) -> &'static [SectionSpec] {
    match kind {
        ReportKind::Run => &RUN_SECTIONS,
        ReportKind::Runs | ReportKind::Failures | ReportKind::Waiting => &LIST_SECTIONS,
        ReportKind::Queues => &QUEUE_SECTIONS,
        ReportKind::Environment => &ENVIRONMENT_SECTIONS,
    }
}

/// What a left-out payload says in its place.
pub const LEFT_OUT: &str =
    "Left out of this export: payloads stay out unless the export includes them.";

/// The sections a report includes, and the ones it leaves out with why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub included: Vec<ReportSection>,
    pub omitted: Vec<ReportSection>,
}

impl Choice {
    pub fn includes(&self, key: &str) -> bool {
        self.included.iter().any(|section| section.key == key)
    }

    /// Moves an included section to the omitted ones, such as when its read failed.
    pub fn leave_out(&mut self, key: &str, reason: impl Into<String>) {
        if let Some(index) = self.included.iter().position(|section| section.key == key) {
            let mut section = self.included.remove(index);
            section.reason = Some(reason.into());
            self.omitted.push(section);
        }
    }
}

/// The sections `requested` names, a comma-separated list such as `graph,timeline`, or the
/// defaults when it is `None`. Unknown names are ignored. Payloads are refused when the policy
/// hides them, whatever the request says.
pub fn choose(kind: ReportKind, requested: Option<&str>, payloads_allowed: bool) -> Choice {
    let asked: Option<Vec<&str>> = requested.map(|list| list.split(',').map(str::trim).collect());
    let mut choice = Choice {
        included: Vec::new(),
        omitted: Vec::new(),
    };

    for spec in sections(kind) {
        let wanted = asked
            .as_ref()
            .map_or(spec.default, |asked| asked.contains(&spec.key));
        let reason = if spec.key == PAYLOADS && !payloads_allowed {
            Some(
                "SPINTO_PAYLOADS=hidden: Spinto shows no payloads, so no export includes them."
                    .to_owned(),
            )
        } else if wanted {
            None
        } else if spec.key == PAYLOADS {
            Some("Off unless the export includes them.".to_owned())
        } else {
            Some("Not chosen for this export.".to_owned())
        };
        let section = ReportSection {
            key: spec.key.to_owned(),
            label: spec.label.to_owned(),
            reason,
        };

        if section.reason.is_none() {
            choice.included.push(section);
        } else {
            choice.omitted.push(section);
        }
    }

    choice
}

/// Each entry's output replaced with why it is left out.
pub fn without_outputs(entries: &mut [Entry]) {
    for entry in entries {
        entry.output = Known::redacted(LEFT_OUT);
    }
}

/// Each failed job's payload replaced with why it is left out. Context names stay: they are names,
/// never values, as the page shows them.
pub fn without_job_payloads(failed: &mut FailedJobs) {
    if let Known::Value { value: page } = &mut failed.page {
        for job in &mut page.items {
            job.payload = Known::redacted(LEFT_OUT);
        }
    }
}

/// How many runs of each status and workflow a list report holds.
pub fn run_counts(runs: &[RunSummary]) -> RunCounts {
    let mut by_status = BTreeMap::new();
    let mut by_workflow = BTreeMap::new();

    for run in runs {
        *by_status.entry(run.status_raw.clone()).or_insert(0) += 1;
        *by_workflow.entry(run.workflow.clone()).or_insert(0) += 1;
    }

    RunCounts {
        runs: runs.len() as u64,
        by_status,
        by_workflow,
    }
}

/// Adds the next page of a list to the pages read so far.
pub fn append<T>(page: &mut Paginated<T>, next: Paginated<T>) {
    page.items.extend(next.items);
    page.next_cursor = next.next_cursor;
    for bound in next.bounds {
        if !page.bounds.contains(&bound) {
            page.bounds.push(bound);
        }
    }
}

/// Every source the records name, once each, in the order they first appear, without row keys
/// and as of the report's read time.
pub fn sources(records: &ReportRecords, read_at: Timestamp) -> Vec<Provenance> {
    fn walk(value: &Value, found: &mut Vec<Provenance>) {
        match value {
            Value::Object(map) => {
                for (key, value) in map {
                    if key == "provenance"
                        && let Ok(provenance) = serde_json::from_value::<Provenance>(value.clone())
                    {
                        found.push(provenance);
                    } else {
                        walk(value, found);
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|item| walk(item, found)),
            _ => {}
        }
    }

    let mut found = Vec::new();
    walk(
        &serde_json::to_value(records).unwrap_or(Value::Null),
        &mut found,
    );

    let mut sources: Vec<Provenance> = Vec::new();
    for provenance in found {
        let source = Provenance {
            key: None,
            read_at,
            ..provenance
        };

        if !sources.contains(&source) {
            sources.push(source);
        }
    }

    sources
}

/// The most rows a list report reads.
pub const MAX_ROWS: u32 = 1_000;

/// The rows a list report reads when the export doesn't say.
pub const DEFAULT_ROWS: u32 = 100;

pub fn rows(requested: Option<u32>) -> u32 {
    requested.unwrap_or(DEFAULT_ROWS).clamp(1, MAX_ROWS)
}

/// The download's file name, such as `spinto-failures-20261202-140311.json`.
pub fn file_name(kind: ReportKind, subject: Option<&str>, read_at: Timestamp) -> String {
    let kind = serde_json::to_value(kind)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| "report".to_owned());
    let subject = subject
        .map(|subject| {
            let safe: String = subject
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                .take(36)
                .collect();
            format!("-{safe}")
        })
        .unwrap_or_default();

    format!(
        "spinto-{kind}{subject}-{}.json",
        read_at.strftime("%Y%m%d-%H%M%S")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::evidence::ReadBound;

    fn keys(sections: &[ReportSection]) -> Vec<&str> {
        sections
            .iter()
            .map(|section| section.key.as_str())
            .collect()
    }

    #[test]
    fn without_a_request_a_run_report_includes_everything_but_payloads() {
        let choice = choose(ReportKind::Run, None, true);

        assert_eq!(
            keys(&choice.included),
            [
                "graph", "timeline", "entries", "attempts", "waits", "checks"
            ]
        );
        assert_eq!(keys(&choice.omitted), ["payloads"]);
        assert_eq!(
            choice.omitted[0].reason.as_deref(),
            Some("Off unless the export includes them.")
        );
    }

    #[test]
    fn a_request_names_the_sections_and_the_rest_say_why_they_are_out() {
        let choice = choose(ReportKind::Run, Some("timeline, payloads,nonsense"), true);

        assert_eq!(keys(&choice.included), ["timeline", "payloads"]);
        assert_eq!(
            keys(&choice.omitted),
            ["graph", "entries", "attempts", "waits", "checks"]
        );
        assert!(
            choice
                .omitted
                .iter()
                .all(|section| section.reason.as_deref() == Some("Not chosen for this export."))
        );
    }

    #[test]
    fn hidden_payloads_are_refused_whatever_the_request_says() {
        for kind in [ReportKind::Run, ReportKind::Queues] {
            let choice = choose(kind, Some("payloads"), false);

            assert!(!choice.includes(PAYLOADS));
            let payloads = choice
                .omitted
                .iter()
                .find(|section| section.key == PAYLOADS)
                .unwrap();
            assert!(
                payloads
                    .reason
                    .as_deref()
                    .unwrap()
                    .starts_with("SPINTO_PAYLOADS=hidden")
            );
        }
    }

    #[test]
    fn a_failed_read_moves_its_section_out_with_the_reason() {
        let mut choice = choose(ReportKind::Queues, None, true);
        choice.leave_out("batches", "Spinto couldn't read batches");
        choice.leave_out("never-included", "ignored");

        assert_eq!(keys(&choice.included), ["queues", "failedJobs"]);
        assert_eq!(keys(&choice.omitted), ["payloads", "batches"]);
        assert_eq!(
            choice.omitted[1].reason.as_deref(),
            Some("Spinto couldn't read batches")
        );
    }

    #[test]
    fn a_report_of_several_pages_keeps_what_each_page_left_out() {
        let page = |item: u8, cut: &[&str]| Paginated {
            items: vec![item],
            next_cursor: None,
            per_page: 1,
            total: Known::value(2),
            bounds: cut
                .iter()
                .map(|id| ReadBound::cut(id, id, 1, 1, Known::value(2), "cut"))
                .collect(),
        };
        let mut first = page(1, &["pageEntries"]);

        append(&mut first, page(2, &["pageEntries", "searchedValues"]));

        let ids: Vec<&str> = first.bounds.iter().map(|bound| bound.id.as_str()).collect();
        assert_eq!(first.items, [1, 2]);
        assert_eq!(ids, ["pageEntries", "searchedValues"]);
    }

    #[test]
    fn rows_stay_between_one_and_the_maximum() {
        assert_eq!(rows(None), DEFAULT_ROWS);
        assert_eq!(rows(Some(0)), 1);
        assert_eq!(rows(Some(25)), 25);
        assert_eq!(rows(Some(50_000)), MAX_ROWS);
    }

    #[test]
    fn file_names_name_the_report_and_its_read_time() {
        let at: Timestamp = "2026-12-02T14:03:11Z".parse().unwrap();

        assert_eq!(
            file_name(ReportKind::Failures, None, at),
            "spinto-failures-20261202-140311.json"
        );
        assert_eq!(
            file_name(
                ReportKind::Run,
                Some("01a234c7-65e3-7c96-8b40-f1ee6d1bd59e\"/../x"),
                at
            ),
            "spinto-run-01a234c7-65e3-7c96-8b40-f1ee6d1bd59e-20261202-140311.json"
        );
    }
}
