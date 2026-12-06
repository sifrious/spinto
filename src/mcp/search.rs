//! `search_workflows`: a bounded keyword search over what the reader already returns. It matches only
//! records that passed the payload policy, never raw rows, so it can't find a redacted value.

use std::collections::HashSet;

use serde::Serialize;

use crate::contracts::evidence::ReadBound;
use crate::contracts::{Known, RunFilters, RunSummary};
use crate::workflows::Reader;

pub const DEFAULT_LIMIT: u32 = 20;
pub const MAX_LIMIT: u32 = 50;

/// The newest run summaries the search reads, at most.
const SUMMARY_SCAN: usize = 500;
/// The newest runs whose whole journal the search reads, at most.
const JOURNAL_SCAN: usize = 25;
const PAGE: u32 = 100;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchOutcome {
    pub query: String,
    pub matches: Vec<Match>,
    pub scanned: Scanned,
    /// Whether the summaries read covered every run in the store, and the journals read covered
    /// every run whose summary was read.
    pub complete: bool,
    /// Whether more matches were found than `limit` let through, or were left to read.
    pub truncated: bool,
    /// What a limit cut in the reads the search made. Absent when nothing was.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bounds: Vec<ReadBound>,
    pub method: &'static str,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scanned {
    pub workflows: usize,
    pub run_summaries: usize,
    pub run_journals: usize,
    pub summary_limit: usize,
    pub journal_limit: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    /// What matched: `runId`, `workflow`, `attribute:<name>`, `entry`, `error`, `entryError`,
    /// `waitingFor` or `observedEntry`.
    pub field: String,
    /// The matching text, as Spinto shows it (errors are redacted).
    pub value: String,
    /// The run it belongs to, when it belongs to one.
    pub run: Option<RunSummary>,
    /// The workflow it belongs to, for workflow-level matches.
    pub workflow: Option<String>,
    /// The journal entry it belongs to, for entry-level matches.
    pub entry_id: Option<String>,
}

const METHOD: &str = "Case-insensitive substring match over workflow names and their observed entry names, the store's run-ID-prefix and attribute search, \
the newest run summaries (workflow, attributes, current entry, waiting tokens, redacted failure), and the journals (entry names and redacted entry errors) \
of the newest runs, as far as a run's page reads them. Payloads are never searched.";

pub async fn search(reader: &Reader, query: &str, limit: usize) -> laravel::Result<SearchOutcome> {
    let needle = query.to_lowercase();
    let contains = |haystack: &str| haystack.to_lowercase().contains(&needle);
    let mut matches = Matches::new(limit);
    let mut scanned = Scanned {
        summary_limit: SUMMARY_SCAN,
        journal_limit: JOURNAL_SCAN,
        ..Scanned::default()
    };

    let (definitions, mut bounds) = reader.bounded_definitions().await?;
    scanned.workflows = definitions.len();

    for definition in &definitions {
        if contains(&definition.name) {
            matches.push(Match::workflow(
                "workflow",
                &definition.name,
                &definition.name,
            ));
        }

        for entry in &definition.observed_entries {
            if contains(entry) {
                matches.push(Match::workflow("observedEntry", entry, &definition.name));
            }
        }
    }

    // The store's own search: run-ID prefixes and attribute values, over every run.
    let found = reader
        .runs(&RunFilters {
            search: Some(query.to_owned()),
            range: Some("all".into()),
            per_page: Some(PAGE.min(limit as u32 * 2)),
            ..RunFilters::default()
        })
        .await?;

    let more_found = found.next_cursor.is_some();
    bounds.extend(found.bounds);
    for run in found.items {
        if run.id.to_lowercase().starts_with(&needle) {
            matches.push(Match::run("runId", &run.id.clone(), run));
        } else if let Some((name, value)) = run.attributes.iter().find(|(_, value)| contains(value))
        {
            let (field, value) = (format!("attribute:{name}"), value.clone());
            matches.push(Match::run(&field, &value, run));
        } else {
            // The store matched it by a rule this substring check doesn't repeat.
            matches.push(Match::run("runIdOrAttribute", query, run));
        }
    }

    // The newest runs, a page at a time.
    let mut cursor = None;
    let mut newest = Vec::new();
    let mut every_run = false;

    while newest.len() < SUMMARY_SCAN {
        let page = reader
            .runs(&RunFilters {
                range: Some("all".into()),
                cursor: cursor.take(),
                per_page: Some(PAGE),
                ..RunFilters::default()
            })
            .await?;

        newest.extend(page.items);
        bounds.extend(page.bounds);

        match page.next_cursor {
            Some(next) => cursor = Some(next),
            None => {
                every_run = true;
                break;
            }
        }
    }

    newest.truncate(SUMMARY_SCAN);
    scanned.run_summaries = newest.len();

    for run in &newest {
        if contains(&run.workflow) {
            matches.push(Match::run("workflow", &run.workflow, run.clone()));
        }

        for (name, value) in &run.attributes {
            if contains(value) {
                matches.push(Match::run(&format!("attribute:{name}"), value, run.clone()));
            }
        }

        if let Some(entry) = run.current_entry.as_value()
            && contains(&entry.name)
        {
            matches.push(Match::run("entry", &entry.name, run.clone()).at(&entry.id));
        }

        for token in &run.waiting_for {
            if contains(token) {
                matches.push(Match::run("waitingFor", token, run.clone()));
            }
        }

        if let Known::Value { value: failure } = &run.failure
            && contains(&failure.message)
        {
            matches.push(Match::run("error", &failure.first_line, run.clone()));
        }
    }

    // The journals of the newest runs, as far as their pages read them: entry names and last errors.
    for run in newest.iter().take(JOURNAL_SCAN) {
        let Some(detail) = reader.run(&run.id).await? else {
            continue;
        };
        scanned.run_journals += 1;
        bounds.extend(
            detail
                .facts
                .evidence
                .bounds
                .iter()
                .filter(|bound| bound.id == "journal" && bound.reason.is_some())
                .cloned(),
        );

        for entry in &detail.entries {
            if contains(&entry.name) {
                matches.push(Match::run("entry", &entry.name, run.clone()).at(&entry.id));
            }

            if let Known::Value { value: error } = &entry.error
                && contains(&error.message)
            {
                matches
                    .push(Match::run("entryError", &error.first_line, run.clone()).at(&entry.id));
            }
        }
    }

    let complete = every_run && scanned.run_journals >= newest.len() && bounds.is_empty();
    let mut distinct: Vec<ReadBound> = Vec::new();
    for bound in bounds {
        if !distinct
            .iter()
            .any(|known| known.id == bound.id && known.reason == bound.reason)
        {
            distinct.push(bound);
        }
    }

    Ok(SearchOutcome {
        query: query.to_owned(),
        truncated: matches.truncated || more_found,
        bounds: distinct,
        matches: matches.found,
        scanned,
        complete,
        method: METHOD,
    })
}

impl Match {
    fn workflow(field: &str, value: &str, workflow: &str) -> Self {
        Self {
            field: field.into(),
            value: value.into(),
            run: None,
            workflow: Some(workflow.into()),
            entry_id: None,
        }
    }

    fn run(field: &str, value: &str, run: RunSummary) -> Self {
        Self {
            field: field.into(),
            value: value.into(),
            workflow: Some(run.workflow.clone()),
            run: Some(run),
            entry_id: None,
        }
    }

    fn at(mut self, entry_id: &str) -> Self {
        self.entry_id = Some(entry_id.into());
        self
    }

    fn key(&self) -> (String, Option<String>, Option<String>, Option<String>) {
        (
            self.field.clone(),
            self.run.as_ref().map(|run| run.id.clone()),
            self.entry_id.clone(),
            self.run.is_none().then(|| self.workflow.clone()).flatten(),
        )
    }
}

/// What makes two matches the same: field, run ID, entry ID and workflow.
type MatchKey = (String, Option<String>, Option<String>, Option<String>);

/// Matches in the order they were found, each once, up to the limit.
struct Matches {
    found: Vec<Match>,
    seen: HashSet<MatchKey>,
    limit: usize,
    truncated: bool,
}

impl Matches {
    fn new(limit: usize) -> Self {
        Self {
            found: Vec::new(),
            seen: HashSet::new(),
            limit,
            truncated: false,
        }
    }

    fn push(&mut self, found: Match) {
        let key = found.key();

        // An `entry` match from a run's summary repeats the one its journal gives.
        if !self.seen.insert(key) {
            return;
        }

        if self.found.len() >= self.limit {
            self.truncated = true;
            return;
        }

        self.found.push(found);
    }
}
