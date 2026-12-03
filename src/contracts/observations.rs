//! Records built from what Spinto's own observer recorded after it was installed: job history
//! (R23), throughput and durations over a window (R24), links between job attempts and runs (R25),
//! queue workers (R26), trace links (R30, R31) and a run's attempt tree (R32).
//!
//! The observer keeps only what nobody else does: the boundaries of job attempts, workflow
//! advances and step tries, run endings, and each worker's check-ins. Anything it didn't see is
//! [`Known::Unknown`] or [`Known::Unsupported`] with the reason, never zero or empty. The
//! TypeScript mirror lives in `resources/js/contracts/observations.ts` and must change with this
//! file.

use std::collections::BTreeMap;

use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use super::evidence::ReadBound;
use super::{AttemptOutcome, DurationStats, ErrorRecord, Known, Provenance, Source};

/// A trace identifier and where to see the trace. A record without a trace identifier carries
/// `Known::Unsupported` instead, saying that tracing isn't configured.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceLink {
    /// The OpenTelemetry trace ID, 32 hex digits.
    pub trace_id: String,
    /// The configured trace viewer's page for the trace, from `SPINTO_TRACE_URL`.
    pub url: Known<String>,
}

/// One attempt of a queued job, as a worker reported it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobAttempt {
    /// `connection:job_id`. A job keeps its ID across releases, retries and `queue:retry`.
    pub job: String,
    /// The attempt's number, starting at 1: how many times a worker reserved the job.
    pub attempt: u32,
    /// The job's registered name. Every workflow advance is `laravel.workflow.advance.v1`.
    pub name: Known<String>,
    pub queue: Known<String>,
    /// How the attempt ended, as the queue reported it: `succeeded`, `released`, `deleted`,
    /// `debounced`, `missing models`, `retrying` or `failed`.
    pub outcome: Known<String>,
    /// When the worker settled the attempt.
    pub finished_at: Known<Timestamp>,
    /// How long the attempt took, including the job's `failed` hook.
    pub duration_ms: Known<i64>,
    /// The error of a job that failed for good, redacted, first line only.
    pub error: Known<ErrorRecord>,
    /// The workflow runs this attempt advanced.
    pub runs: Vec<String>,
    pub trace: Known<TraceLink>,
    /// `observation` for an attempt Spinto saw, `derived` for a gap in the attempt numbers.
    pub source: Source,
}

/// A job attempt that advanced a workflow run, from both sides (R25).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunJobLink {
    pub run_id: String,
    pub workflow: String,
    pub job: String,
    pub job_attempt: u32,
    /// When the advance ended. Unknown when its worker stopped first.
    pub advanced_at: Known<Timestamp>,
    /// `succeeded` or `failed`, as the advance's span reported it.
    pub advance_outcome: Known<String>,
    /// How the job attempt ended, as the queue reported it.
    pub job_outcome: Known<String>,
    pub source: Source,
}

/// Everything Spinto observed of one job (R23, R25).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobHistory {
    pub job: String,
    pub name: Known<String>,
    pub queue: Known<String>,
    /// In attempt order. An attempt number below the highest that Spinto has no observation of is
    /// listed with `source: derived` and unknown values, never skipped. A job put back on its queue
    /// after it failed, as `queue:retry` does, counts from 1 again: its numbers then repeat, and
    /// the attempts are in the order they ended.
    pub attempts: Vec<JobAttempt>,
    /// The error the job failed for good with.
    pub failed: Known<ErrorRecord>,
    pub runs: Vec<RunJobLink>,
    pub provenance: Provenance,
    /// What a limit left out. Absent when nothing was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bounds: Vec<ReadBound>,
}

/// What the job attempts in a window counted (R24). `aggregation` says what was counted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobThroughput {
    /// `1h`, `24h`, `7d`, `30d` or `all`.
    pub range: String,
    /// The window's start: the range's start, or the retention window's when that is later.
    pub since: Timestamp,
    pub until: Timestamp,
    /// Job attempts that ended in the window.
    pub attempts: u64,
    /// Attempts per minute over the window, to two decimal places.
    pub per_minute: f64,
    pub by_outcome: BTreeMap<String, u64>,
    pub durations: DurationStats,
    /// The same numbers for each job name, busiest first.
    pub jobs: Vec<JobNameThroughput>,
    pub aggregation: Vec<String>,
    /// What a limit left out of the numbers above. Absent when nothing was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bounds: Vec<ReadBound>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobNameThroughput {
    pub name: String,
    pub attempts: u64,
    pub by_outcome: BTreeMap<String, u64>,
    pub durations: DurationStats,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkerLiveness {
    /// Checked in within the last two check-in intervals.
    Seen,
    /// Missed two check-ins: stopped, killed or stalled.
    NotSeen,
}

/// One queue worker process, as it checked in with Spinto (R26).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Worker {
    pub host: String,
    pub pid: u32,
    /// When the process first checked in.
    pub started_at: Timestamp,
    pub connection: String,
    /// The queues the process works, in priority order.
    pub queues: Vec<String>,
    pub last_seen_at: Timestamp,
    pub liveness: WorkerLiveness,
    /// When a worker that doesn't check in again counts as not seen.
    pub not_seen_after: Timestamp,
    pub source: Source,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workers {
    pub check_in_seconds: u64,
    pub workers: Vec<Worker>,
    pub provenance: Provenance,
    /// What a limit left out. Absent when nothing was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bounds: Vec<ReadBound>,
}

/// One run's observed work, nested: job attempts, the advances inside them, and the step tries
/// inside those (R32).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptTree {
    pub run_id: String,
    pub job_attempts: Vec<TreeJobAttempt>,
    /// The job attempts that advanced the run, for linking both ways.
    pub links: Vec<RunJobLink>,
    /// What the tree can't show, such as step tries the runtime counted that Spinto never saw.
    pub gaps: Vec<String>,
    pub provenance: Provenance,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeJobAttempt {
    /// Unsupported for step tries that ran outside a queued job.
    pub attempt: Known<JobAttempt>,
    pub advances: Vec<TreeAdvance>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeAdvance {
    pub workflow: String,
    pub outcome: Known<String>,
    pub started_at: Known<Timestamp>,
    pub finished_at: Known<Timestamp>,
    pub duration_ms: Known<i64>,
    pub tries: Vec<TreeStepTry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeStepTry {
    /// The journal entry's ID, `step:name`. A step whose first try hasn't ended has no entry yet.
    pub entry_id: String,
    pub name: String,
    /// The try's number as the runtime numbered it. A try a killed worker cut short isn't
    /// counted, so the try after it carries the same number.
    pub attempt: u32,
    /// `notYet` while the try runs.
    pub outcome: Known<AttemptOutcome>,
    pub started_at: Known<Timestamp>,
    pub finished_at: Known<Timestamp>,
    pub duration_ms: Known<i64>,
    pub error: Known<ErrorRecord>,
}
