//! `spinto.v1` reports: the records one page shows for the chosen filters, cut to the chosen
//! sections, with the filters, the read time and the omitted sections attached (SPEC R80, R81).
//! The dashboard serves a report as a JSON download and as a printable page, from the same value.
//! The TypeScript mirror is `resources/js/contracts/exports.ts` and must change with this file.

use std::collections::BTreeMap;

use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use super::evidence::RunFacts;
use super::observations::AttemptTree;
use super::queues::{BatchSummary, FailedJobs, QueueDepth};
use super::{
    Capabilities, Entry, ErrorRecord, EvidenceCheck, ExecutionGraph, Known, Paginated, Payload,
    Provenance, RunSummary, TimelineEvent, WaitCondition,
};

/// Which page a report reproduces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReportKind {
    Run,
    Runs,
    Failures,
    Waiting,
    Queues,
    Environment,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub contract_version: String,
    pub kind: ReportKind,
    pub title: String,
    /// The host application's `config.app.name`.
    pub application: String,
    /// When Spinto read the records. Every read in the report shares it.
    pub read_at: Timestamp,
    /// The filters the records were read with, in the page's words.
    pub filters: Vec<ReportFilter>,
    /// The sections the report includes, in order.
    pub sections: Vec<ReportSection>,
    /// The sections it leaves out, each with why.
    pub omitted: Vec<ReportSection>,
    /// The payload policy every record passed through: `redacted` or `hidden`.
    pub payloads: String,
    /// Where the records came from: each source once, without row keys.
    pub provenance: Vec<Provenance>,
    pub records: ReportRecords,
}

/// A filter the records were read with: its query string key and value, and both in words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportFilter {
    pub key: String,
    pub label: String,
    pub value: String,
    /// The value as the page's filter shows it, such as `Last 7 days` for `7d`.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportSection {
    pub key: String,
    pub label: String,
    /// Why an omitted section is left out. `None` for an included one.
    pub reason: Option<String>,
}

/// The records of the included sections. Each report kind fills its own fields; the rest are
/// absent. The graph and the timeline draw from the journal, so either one brings `entries`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportRecords {
    /// One run: always.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<RunSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<Known<ErrorRecord>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_keys: Option<Known<Vec<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub graph: Option<ExecutionGraph>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeline: Option<Vec<TimelineEvent>>,
    /// Without the payloads section, each entry's output is `redacted` with the reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entries: Option<Vec<Entry>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waits: Option<Vec<WaitCondition>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<Vec<EvidenceCheck>>,
    /// How far the run's records can be trusted. One run: always, whatever the export leaves out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facts: Option<RunFacts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempt_tree: Option<AttemptTree>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<Payload>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<Payload>,

    /// A list of runs: how many of each status and workflow the report holds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<RunCounts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runs: Option<Paginated<RunSummary>>,

    /// Queues.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub queues: Option<Vec<QueueDepth>>,
    /// Without the payloads section, each failed job's payload is `redacted` with the reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed_jobs: Option<FailedJobs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batches: Option<Paginated<BatchSummary>>,

    /// The environment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<Capabilities>,
}

/// The runs a list report holds, counted. Derived from those runs only, never from the store.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunCounts {
    pub runs: u64,
    /// By the status the runtime saved, such as `failed`.
    pub by_status: BTreeMap<String, u64>,
    pub by_workflow: BTreeMap<String, u64>,
}
