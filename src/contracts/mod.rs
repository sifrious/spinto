//! The normalized records the dashboard, its MCP tools and its tests share: `spinto.v1`.
//!
//! Every record is built from the workflow runtime's own persisted rows. Fields that the runtime
//! doesn't record are [`Known::Unsupported`]; fields the dashboard hides are [`Known::Redacted`];
//! a run that hasn't reached something yet is [`Known::NotYet`]. Derived values say how they
//! were derived. The TypeScript mirror lives in `resources/js/contracts/spinto.ts` and must change
//! with this file.

use std::collections::BTreeMap;

use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use evidence::{ReadBound, RunFacts};

pub mod admin;
pub mod checks;
pub mod evidence;
pub mod exports;
pub mod observations;
pub mod queues;

/// The version of these contracts, sent with every page and MCP response.
pub const CONTRACT_VERSION: &str = "spinto.v1";

/// A value as the dashboard knows it. Absence has five distinct meanings, and they never collapse
/// into one another or into an empty value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Known<T> {
    /// The runtime recorded this value.
    Value { value: T },
    /// The runtime recorded that there is nothing here, such as the error of a step that succeeded.
    None,
    /// The run hasn't got this far, such as the finish time of a running run.
    NotYet,
    /// The runtime recorded it once, but it is gone: purged when the run finished, or pruned.
    Unavailable { reason: String },
    /// The runtime recorded it, and the dashboard's payload policy hides it.
    Redacted { reason: String },
    /// This runtime or store doesn't record it at all.
    Unsupported { reason: String },
    /// The dashboard can't tell, such as a raw value it doesn't recognize.
    Unknown { reason: String },
}

impl<T> Known<T> {
    pub fn value(value: T) -> Self {
        Self::Value { value }
    }

    pub fn from_option(value: Option<T>, missing: Self) -> Self {
        value.map_or(missing, Self::value)
    }

    pub fn unsupported(reason: impl Into<String>) -> Self {
        Self::Unsupported {
            reason: reason.into(),
        }
    }

    pub fn unavailable(reason: impl Into<String>) -> Self {
        Self::Unavailable {
            reason: reason.into(),
        }
    }

    pub fn redacted(reason: impl Into<String>) -> Self {
        Self::Redacted {
            reason: reason.into(),
        }
    }

    pub fn unknown(reason: impl Into<String>) -> Self {
        Self::Unknown {
            reason: reason.into(),
        }
    }

    pub fn as_value(&self) -> Option<&T> {
        match self {
            Self::Value { value } => Some(value),
            _ => None,
        }
    }
}

/// Where a record came from, precisely enough to find the row again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provenance {
    pub source: Source,
    /// The workflow store's name in `config.workflow`, such as `database`. For queue records, the
    /// `config.queue` entry they come from, such as `queue.failed`.
    pub store: String,
    /// The database connection the store reads, or `None` for the default connection.
    pub connection: Option<String>,
    /// The table the record was read from.
    pub table: Option<String>,
    /// The row's key, such as `id=01a2…` or `run_id=01a2…, kind=step, name=charge card`.
    pub key: Option<String>,
    /// When the dashboard read the row.
    pub read_at: Timestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// Read from the workflow store's own tables.
    WorkflowStore,
    /// Returned by the runtime's public API, such as `laravel::workflow::find`,
    /// `QueueManager::sizes` or `laravel::queue::find_batch`.
    RuntimeApi,
    /// Computed by the dashboard from store records; the record says how.
    Derived,
    /// A hand-written fixture. Never acceptable as runtime evidence.
    Fixture,
    /// Recorded by Spinto's own observer from the runtime's job events and tracing spans, after
    /// Spinto was installed.
    Observation,
    /// Read from the queue's own tables: failed jobs and batches.
    QueueStore,
}

/// A run's status as the runtime saved it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RunStatus {
    Pending,
    Running,
    Waiting,
    Completed,
    Failed,
    Cancelled,
    /// A value this version of the dashboard doesn't know; `statusRaw` holds it.
    Unrecognized,
}

impl RunStatus {
    pub fn from_raw(raw: &str) -> Self {
        match raw {
            "pending" => Self::Pending,
            "running" => Self::Running,
            "waiting" => Self::Waiting,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            _ => Self::Unrecognized,
        }
    }

    pub const fn has_ended(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

/// What a run is doing right now, derived from its status and its pending entry. `Waiting` in the
/// runtime covers sleeping, waiting for a resume, and waiting to retry a step; this tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Activity {
    /// Pending and due: queued for its next advance.
    Queued,
    /// A worker holds the run's lease.
    Running,
    /// Suspended on `run.sleep`.
    Sleeping,
    /// Suspended on `run.wait_for` or an inbox until something resumes it.
    AwaitingResume,
    /// A step failed and is waiting out its backoff.
    RetryScheduled,
    /// Waiting, and its wake time passed with no advance: its wake-up job is late or lost.
    Overdue,
    /// A resume delivered the value the run waits for (`workflow_waits.resumed_at` is set), and
    /// the run waits for a worker to read it.
    AwaitingWorker,
    /// Running, and its lease (`leased_until`) passed: the worker advancing it stopped or stalled.
    LeaseLapsed,
    /// Ended.
    Finished,
    /// Waiting, but the pending entry doesn't say why.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryKind {
    Step,
    Sleep,
    Wait,
    Inbox,
    Unrecognized,
}

impl EntryKind {
    pub fn from_raw(raw: &str) -> Self {
        match raw {
            "step" => Self::Step,
            "sleep" => Self::Sleep,
            "wait" => Self::Wait,
            "inbox" => Self::Inbox,
            _ => Self::Unrecognized,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryStatus {
    Pending,
    Completed,
    Failed,
    /// The run ended (completed, failed or cancelled) while the entry was pending. The store still
    /// says `pending`, but nothing will move the entry on, and its scheduled time no longer applies.
    Abandoned,
    Unrecognized,
}

impl EntryStatus {
    pub fn from_raw(raw: &str) -> Self {
        match raw {
            "pending" => Self::Pending,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            _ => Self::Unrecognized,
        }
    }
}

/// A JSON value after the payload policy ran over it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactedJson {
    pub json: serde_json::Value,
    /// JSON pointers of the values the policy replaced, such as `/billing_token`.
    pub redacted_paths: Vec<String>,
    /// Whether the value was cut to the policy's size limit.
    pub truncated: bool,
    /// The stored text's size before redaction.
    pub bytes: usize,
}

pub type Payload = Known<RedactedJson>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorRecord {
    /// The error text with secrets redacted.
    pub message: String,
    pub first_line: String,
}

/// A pointer to one journal entry of a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryRef {
    /// Stable within a run: `kind:name`, such as `step:charge card`.
    pub id: String,
    pub index: u32,
    pub kind: EntryKind,
    pub name: String,
    pub status: EntryStatus,
}

/// One row of the runs explorer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSummary {
    pub id: String,
    pub workflow: String,
    pub status: RunStatus,
    pub status_raw: String,
    pub activity: Activity,
    /// `connection:queue`, such as `database:default`.
    pub queue: String,
    pub created_at: Timestamp,
    pub finished_at: Known<Timestamp>,
    /// When the runtime will next advance the run on its own: a sleep's end, a retry, a wait's timeout.
    pub wake_at: Known<Timestamp>,
    /// The latest timestamp in the run or its entries. Derived.
    pub last_activity_at: Timestamp,
    /// Finished runs: `finished_at - created_at`. Unfinished runs: elapsed until `read_at`. Derived.
    pub duration_ms: i64,
    pub duration_is_final: bool,
    /// The pending entry, or the last entry the run reached.
    pub current_entry: Known<EntryRef>,
    /// Tries of the current entry, when it is a step.
    pub tries: Known<u32>,
    pub failure: Known<ErrorRecord>,
    pub attributes: BTreeMap<String, String>,
    pub waiting_for: Vec<String>,
    pub purged: bool,
    pub provenance: Provenance,
}

/// One try of a step. The runtime keeps a step's try count and its last error only, so earlier
/// tries' errors and times are [`Known::Unsupported`], and a try a crashed worker never reported
/// isn't counted at all.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub number: u32,
    pub outcome: AttemptOutcome,
    pub error: Known<ErrorRecord>,
    /// When Spinto's observer saw the try start. Absent when it didn't: the store keeps no start
    /// time for a try.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<Timestamp>,
    pub finished_at: Known<Timestamp>,
    /// For the last try of a pending step: when the runtime will try again.
    pub retry_at: Known<Timestamp>,
    pub source: Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AttemptOutcome {
    Succeeded,
    /// Failed, and a later try followed.
    Failed,
    /// Failed, and the runtime will try again at `retry_at`.
    FailedWillRetry,
    /// Failed for good: out of tries or fatal.
    FailedFinal,
    /// Started, and its worker stopped before the try ended. The runtime doesn't count such a
    /// try, so only an observation shows it.
    Interrupted,
}

/// One line of a run's journal: a step, a sleep, a wait, or an inbox value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub index: u32,
    pub kind: EntryKind,
    pub kind_raw: String,
    pub name: String,
    pub status: EntryStatus,
    pub status_raw: String,
    pub tries: u32,
    /// When the run first reached the entry.
    pub started_at: Timestamp,
    /// `None` for an abandoned entry, which never finished.
    pub finished_at: Known<Timestamp>,
    /// Scheduled, not actual: when the sleep ends, the wait times out, or the step is tried again.
    /// `None` once the entry is abandoned.
    pub wake_at: Known<Timestamp>,
    /// An abandoned entry's stored `wake_at`, which stopped applying when its run ended. Never
    /// shown as upcoming; a replay of the run before its end shows it as the entry's `wake_at`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lapsed_wake_at: Option<Timestamp>,
    /// How a wait or an inbox read ended. `NotYet` while it is pending, `None` for an abandoned one
    /// and for any other entry, and `Unavailable` when the store no longer says.
    #[serde(default = "ended_by_unknown")]
    pub ended_by: Known<WaitEnd>,
    /// Whether `ended_by` is the timeout, as Spinto 0.1 wrote it. Absent when that isn't known, where
    /// 0.1 said `false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timed_out: Option<bool>,
    /// `NotYet` while the entry is pending, and `None` once it is abandoned.
    pub output: Payload,
    pub error: Known<ErrorRecord>,
    /// From reaching the entry to finishing it, or, for an abandoned entry, to the run's end.
    pub duration_ms: Known<i64>,
    pub attempts: Vec<Attempt>,
    pub provenance: Provenance,
}

/// What ended a wait or an inbox read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WaitEnd {
    Resumed,
    TimedOut,
}

/// What a record of Spinto 0.1 says of it.
fn ended_by_unknown() -> Known<WaitEnd> {
    Known::unknown("the record is from Spinto 0.1, which didn't write how a wait ended")
}

/// A token a run owns or waits on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitCondition {
    pub token: String,
    pub kind: EntryKind,
    pub entry_id: Known<String>,
    pub state: WaitState,
    pub since: Known<Timestamp>,
    /// Scheduled timeout, if the wait has one.
    pub timeout_at: Known<Timestamp>,
    /// When a resume delivered the value. Kept by the store only while the run owns the token.
    pub resumed_at: Known<Timestamp>,
    pub provenance: Provenance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WaitState {
    Waiting,
    Resumed,
    TimedOut,
    /// Claimed at start, not waited on yet.
    Claimed,
    /// The records don't say. The wait ended, and the store deleted what tells a resume from a timeout
    /// when the run finished; or the run still waits, and Spinto couldn't read whether the value has
    /// arrived; or the token's entry wasn't read.
    Unknown,
    /// The run ended (completed, failed or cancelled) while it waited: nothing resumed the wait,
    /// and its timeout no longer applies.
    Abandoned,
}

/// A point on the run's timeline. Ordered by `at`, then by the order the runtime recorded entries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineEvent {
    pub seq: u32,
    pub at: Timestamp,
    pub kind: TimelineKind,
    pub entry_id: Option<String>,
    pub label: String,
    pub detail: Option<String>,
    /// `workflowStore` when the timestamp is a stored column, `derived` otherwise.
    pub source: Source,
    /// The column the time came from, such as `workflow_steps.finished_at`.
    pub field: String,
    /// What the event said before `earlier.until`, for a replay of the run as it stood then. The
    /// live view shows only the event itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub earlier: Option<EarlierEvent>,
}

/// A timeline event as the records read before a later record changed it: an interrupted try was
/// a started try until an observation showed its job attempt had ended, and an abandoned entry
/// was pending, with its scheduled time, until its run ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EarlierEvent {
    /// When the later record arrived.
    pub until: Timestamp,
    pub kind: TimelineKind,
    pub label: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TimelineKind {
    RunCreated,
    EntryReached,
    EntryCompleted,
    EntryFailed,
    RetryScheduled,
    SleepScheduled,
    WaitResumed,
    WaitTimedOut,
    RunCompleted,
    RunFailed,
    RunCancelled,
    /// A scheduled time still in the future: shown, never treated as having happened.
    Scheduled,
    /// Observed: a step try started.
    TryStarted,
    /// Observed: a step try succeeded.
    TrySucceeded,
    /// Observed: a step try failed.
    TryFailed,
    /// Observed: a step try started, and its worker stopped before it ended.
    TryInterrupted,
    /// Observed: a queued job attempt advanced the run.
    Advanced,
    /// A span of the run's history Spinto has no observation of.
    Gap,
}

/// The execution as observed: what ran, in what order, and what overlapped. It is not the
/// workflow's declared control flow, which the runtime doesn't expose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionGraph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub frontier: Frontier,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphNode {
    /// An entry ID, or `run:start` / `run:end` / `run:frontier`. `run:unread`, a frontier right
    /// after the start, stands for the earlier entries of a journal longer than Spinto reads.
    pub id: String,
    pub entry_index: Option<u32>,
    pub kind: GraphNodeKind,
    pub label: String,
    pub status: Option<EntryStatus>,
    /// Column in observed order; entries that overlapped in time share a column.
    pub column: u32,
    /// Row within the column.
    pub lane: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphNodeKind {
    Start,
    Step,
    Sleep,
    Wait,
    Inbox,
    End,
    /// Where an unfinished run stands. What comes next is unknown, and the graph doesn't guess.
    Frontier,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphEdge {
    pub from: String,
    pub to: String,
    pub kind: GraphEdgeKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphEdgeKind {
    /// `to` was reached after `from` finished. At `run:unread` it says only that the journal has
    /// the unread entries in between.
    ObservedSequence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Frontier {
    pub kind: FrontierKind,
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FrontierKind {
    Finished,
    Suspended,
    Running,
    Queued,
}

/// Checks that tie what the dashboard shows to what the runtime holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceCheck {
    pub id: String,
    pub label: String,
    pub outcome: CheckOutcome,
    pub detail: String,
    pub source: Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CheckOutcome {
    Pass,
    Fail,
    Blocked,
    NotRun,
}

/// Everything the run detail page shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunDetail {
    pub run: RunSummary,
    pub input: Payload,
    pub output: Payload,
    pub error: Known<ErrorRecord>,
    /// Names of the context values the run started with. Values are never shown; hidden context
    /// values aren't even named.
    pub context_keys: Known<Vec<String>>,
    pub entries: Vec<Entry>,
    pub waits: Vec<WaitCondition>,
    pub timeline: Vec<TimelineEvent>,
    pub graph: ExecutionGraph,
    pub evidence: Vec<EvidenceCheck>,
    /// How far all of the above can be trusted, as facts none of which stands in for another. A
    /// record of Spinto 0.1 has none, and reads as unknown.
    #[serde(default = "RunFacts::unrecorded")]
    pub facts: RunFacts,
}

/// One page of a list, newest first. Pass `nextCursor` back as it is: it says where the next page
/// starts, and the pages together hold every record exactly once, however many share a time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Paginated<T> {
    pub items: Vec<T>,
    pub per_page: u32,
    pub next_cursor: Option<String>,
    pub total: Known<u64>,
    /// What a limit left out of the items or the total. Absent when nothing was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bounds: Vec<ReadBound>,
}

/// The filters of the runs explorer, as they appear in its URL.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunFilters {
    pub status: Option<String>,
    pub workflow: Option<String>,
    /// A run ID prefix, or text matched against attribute values.
    pub search: Option<String>,
    /// `name=value`.
    pub attribute: Option<String>,
    /// `1h`, `24h`, `7d`, `30d` or `all`.
    pub range: Option<String>,
    pub cursor: Option<String>,
    pub per_page: Option<u32>,
}

/// The overview: counts and durations over a time range. `aggregation` states exactly what each
/// number counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub range: String,
    pub since: Known<Timestamp>,
    /// Runs created in the range, by status.
    pub created_by_status: BTreeMap<String, u64>,
    /// Unfinished runs right now, regardless of range, by activity.
    pub active_by_activity: BTreeMap<String, u64>,
    /// Steps in the range with more than one try.
    pub retried_steps: u64,
    /// Durations of runs that finished in the range, in milliseconds.
    pub durations: DurationStats,
    pub recent_failures: Vec<RunSummary>,
    pub recent_runs: Vec<RunSummary>,
    pub workflows: Vec<WorkflowTotals>,
    pub aggregation: Vec<String>,
    /// What a limit left out of the numbers above. Absent when nothing was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bounds: Vec<ReadBound>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DurationStats {
    pub count: u64,
    pub p50_ms: Known<i64>,
    pub p95_ms: Known<i64>,
    pub max_ms: Known<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowTotals {
    pub workflow: String,
    pub by_status: BTreeMap<String, u64>,
}

/// A workflow name, as observed in runs and, if the host registered it with Spinto, as declared.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowDefinition {
    pub name: String,
    pub registered: Known<RegisteredWorkflow>,
    pub runs: u64,
    pub first_seen: Known<Timestamp>,
    pub last_seen: Known<Timestamp>,
    pub by_status: BTreeMap<String, u64>,
    /// Step names seen in this workflow's runs, in first-reached order. Observed, not declared.
    pub observed_entries: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisteredWorkflow {
    pub rust_type: String,
    pub queue: Option<String>,
}

/// What this runtime and store let the dashboard see and do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub contract_version: String,
    pub store: StoreInfo,
    /// Listing, counting and searching runs. Needs the database store.
    pub listing: Known<bool>,
    pub step_outputs: Known<bool>,
    /// `tryCountAndLastError`: what the runtime records per step.
    pub attempt_history: String,
    /// Runtime events the dashboard can listen for.
    pub runtime_events: Vec<String>,
    /// Always `true` at launch: Spinto never writes to workflow tables.
    pub read_only: bool,
    pub schema: SchemaCheck,
    pub payloads: String,
    /// Queue sizes, failed jobs, batches, job history, tracing and the hosting platform.
    pub queues: queues::QueueCapabilities,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreInfo {
    pub name: String,
    pub driver: String,
    pub connection: Option<String>,
    pub tables: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaCheck {
    pub outcome: CheckOutcome,
    pub missing: Vec<String>,
    pub detail: String,
}
