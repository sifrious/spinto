//! `spinto.v1` records for queues, failed jobs and batches, read from what the queue runtime
//! already keeps: the drivers' own counts, the `failed_jobs` table, and the batch tables. Spinto
//! stores none of it. The TypeScript mirror is `resources/js/contracts/queues.ts` and must change
//! with this file.

use std::collections::BTreeMap;

use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use super::admin::Action;
use super::{ErrorRecord, EvidenceCheck, Known, Paginated, Payload, Provenance, SchemaCheck};

/// How a driver counts the jobs on a queue, as its own `QueueSizes::approximate` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SizeAccuracy {
    /// The driver counts every job, as `database` and `redis` do.
    Exact,
    /// The driver estimates, as SQS does for `sqs` and `cloud`.
    Approximate,
}

/// A configured queue connection's default queue, with the driver's counts at read time.
///
/// Every count shares the driver's answer: a value with [`accuracy`](Self::accuracy), or the same
/// absence when the driver keeps no jobs (`sync`, `discard`), doesn't count them (a custom driver),
/// or couldn't be asked. A count the driver didn't report is never 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueDepth {
    /// The connection's name in `config.queue.connections`.
    pub connection: String,
    pub driver: String,
    /// The queue Spinto asked about: the connection's configured queue, unless a caller named one.
    pub queue: String,
    /// Whether this is `config.queue.default`.
    pub is_default: bool,
    pub accuracy: Known<SizeAccuracy>,
    /// Jobs a worker can take now, including those whose reservation lapsed.
    pub pending: Known<u64>,
    /// Jobs waiting out a delay or a release.
    pub delayed: Known<u64>,
    /// Jobs a worker holds now.
    pub reserved: Known<u64>,
    /// When the oldest pending job was dispatched. `none` when nothing is pending.
    pub oldest_pending_at: Known<Timestamp>,
    /// Read time minus `oldestPendingAt`. Derived.
    pub oldest_pending_age_ms: Known<i64>,
    pub provenance: Provenance,
}

/// Where Laravel Cloud shows what it manages. Cloud gives an application no organization or
/// environment ID, so Spinto can't build links to a page inside Cloud: this is the
/// environment's dashboard when `SPINTO_CLOUD_URL` names it, and Cloud's front page otherwise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudLink {
    pub url: String,
    /// Whether the URL is `SPINTO_CLOUD_URL`.
    pub configured: bool,
    /// What to open there, such as `Queues, then Failed jobs`.
    pub label: String,
}

/// One row of the `failed_jobs` table: a job that failed for good.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedJob {
    /// `failed_jobs.id`, the list's cursor.
    pub id: i64,
    /// The job's ID, which `queue:retry` and `queue:forget` take.
    pub job_id: String,
    /// The payload's `display_name`, or its `job` name, as `queue:failed` shows it.
    pub name: Known<String>,
    pub connection: String,
    pub queue: String,
    pub failed_at: Timestamp,
    /// The error the job failed with, redacted.
    pub error: ErrorRecord,
    /// The stored payload after the payload policy, with `hidden_context` removed and the logged
    /// context's values left out.
    pub payload: Payload,
    /// The names of the logged context values the job was dispatched with. Hidden ones aren't named.
    pub context_keys: Known<Vec<String>>,
    /// The batch the job belongs to, from its payload.
    pub batch_id: Known<String>,
    /// What can be done with the job, each with its command. The first release runs none of them.
    pub actions: Vec<Action>,
    pub provenance: Provenance,
}

/// The filters of the failed jobs list, as they appear in its URL.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedJobFilters {
    pub connection: Option<String>,
    pub queue: Option<String>,
    /// The `id` of the last job on the previous page.
    pub cursor: Option<String>,
    pub per_page: Option<u32>,
}

/// The failed jobs list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedJobs {
    pub filters: FailedJobFilters,
    /// Matching `failed_jobs` rows, newest first. Unsupported when the application doesn't keep
    /// failed jobs, or when the filter names the `cloud` connection, whose failed jobs Laravel
    /// Cloud keeps instead.
    pub page: Known<Paginated<FailedJob>>,
    /// Where Laravel Cloud keeps the `cloud` connection's failed jobs. Unsupported when the
    /// application has no `cloud` connection.
    pub cloud: Known<CloudLink>,
    /// Commands for every failed job at once.
    pub actions: Vec<Action>,
}

/// Where a batch stands, from its `cancelled_at` and `finished_at`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BatchState {
    /// Some jobs haven't run yet.
    InProgress,
    /// Every job succeeded, failed or was skipped.
    Finished,
    /// Cancelled, by a failure in a batch that doesn't allow failures or by `cancel_batch`.
    /// Workers skip its jobs that haven't run.
    Cancelled,
}

/// One row of `job_batches`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchSummary {
    pub id: String,
    pub name: Known<String>,
    pub state: BatchState,
    pub total_jobs: u64,
    /// Jobs still to run: not succeeded, skipped or failed, so a finished batch has none. Derived:
    /// the runtime's `pending_jobs` counts a failed job until a retry of it succeeds, so this is
    /// `pending_jobs - failed_jobs`. `totalJobs = processedJobs + pendingJobs + failedJobs`.
    pub pending_jobs: u64,
    /// Jobs that failed for good and haven't succeeded on a retry since.
    pub failed_jobs: u64,
    /// Jobs that succeeded or were skipped: total minus the runtime's `pending_jobs`, as the
    /// runtime counts them. Derived.
    pub processed_jobs: u64,
    /// Whether the batch keeps running after a job fails, from its options.
    pub allow_failures: Known<bool>,
    pub created_at: Timestamp,
    pub cancelled_at: Known<Timestamp>,
    pub finished_at: Known<Timestamp>,
    pub provenance: Provenance,
}

/// A member's status in `job_batch_jobs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MemberStatus {
    Pending,
    Succeeded,
    Failed,
    Skipped,
    /// A value this version of the dashboard doesn't know; `statusRaw` holds it.
    Unrecognized,
}

/// One row of `job_batch_jobs`. A member is a job, or a batch nested in the batch's chains.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchMember {
    /// The job's ID, which is also `failed_jobs.job_id` when it failed.
    pub job_id: String,
    pub status: MemberStatus,
    pub status_raw: String,
}

/// One batch with its members, checked against the runtime's `find_batch`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchDetail {
    pub batch: BatchSummary,
    /// Members in dispatch order, up to a limit an evidence check names.
    pub members: Vec<BatchMember>,
    /// Every member row by status, counted over all of them.
    pub members_by_status: BTreeMap<String, u64>,
    pub actions: Vec<Action>,
    pub evidence: Vec<EvidenceCheck>,
}

/// The filters of the batch list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchFilters {
    /// The `id` of the last batch on the previous page.
    pub cursor: Option<String>,
    pub per_page: Option<u32>,
}

/// How one connection's driver reports queue sizes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SizeSupport {
    pub connection: String,
    pub driver: String,
    pub accuracy: Known<SizeAccuracy>,
}

/// Database tables Spinto reads, and whether they have the columns it reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableSource {
    /// The database connection, or `None` for the default connection.
    pub connection: Option<String>,
    pub tables: Vec<String>,
    pub schema: SchemaCheck,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlatformKind {
    LaravelCloud,
    SelfHosted,
}

/// Where the application runs, from the signals Laravel Cloud sets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Platform {
    pub kind: PlatformKind,
    /// The signals found, such as `LARAVEL_CLOUD=1`.
    pub signals: Vec<String>,
    /// Laravel Cloud's own pages for what it manages: managed-queue failed jobs, logs and workers.
    pub cloud: Known<CloudLink>,
}

/// What this deployment can report about queues and jobs. Each unsupported capability says why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueCapabilities {
    /// For each configured connection, how its driver reports queue sizes.
    pub sizes: Vec<SizeSupport>,
    /// The table failed jobs are listed from, for every connection but `cloud`.
    pub failed_jobs: Known<TableSource>,
    /// Laravel Cloud, which keeps the `cloud` connection's failed jobs.
    pub cloud_failed_jobs: Known<CloudLink>,
    /// The batch tables.
    pub batches: Known<TableSource>,
    /// Job attempts Spinto observed since it was installed.
    pub job_history: Known<TableSource>,
    /// Whether the application exports traces.
    pub tracing: Known<String>,
    pub platform: Platform,
}
