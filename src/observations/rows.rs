//! The rows of Spinto's two tables, as plain data. STATE.md defines both relations.

use laravel::time::Timestamp;

/// Spinto's observations table.
pub const OBSERVATIONS: &str = "spinto_observations";

/// Spinto's worker check-ins table.
pub const SIGHTINGS: &str = "spinto_worker_sightings";

/// A job attempt the worker settled (`JobProcessed`).
pub const JOB_ATTEMPT: &str = "job-attempt";
/// A job that failed for good (`JobFailed`).
pub const JOB_FAILED: &str = "job-failed";
/// A workflow advance ended (the `workflow` span closed).
pub const ADVANCE: &str = "advance";
/// A step try started (the `step` span opened).
pub const STEP_STARTED: &str = "step-started";
/// A step try ended (the `step` span closed).
pub const STEP_TRY: &str = "step-try";
/// A run ended (`RunCompleted`, `RunFailed` or `RunCancelled`).
pub const RUN_ENDED: &str = "run-ended";

/// One `spinto_observations` row. The key is (`kind`, `subject`, `part`, `attempt`, `at`).
#[derive(Debug, Clone, PartialEq, Eq, laravel::db::FromRow)]
pub struct ObservationRow {
    pub kind: String,
    /// `connection:job_id` for `job-attempt` and `job-failed`, the run ID otherwise.
    pub subject: String,
    /// The entry ID (`step:name`) for `step-started` and `step-try`, empty otherwise.
    pub part: String,
    /// The job attempt for `job-attempt` and `job-failed`, `workflow.attempt` for `step-started`
    /// and `step-try`, 0 otherwise.
    pub attempt: i64,
    /// When the native signal fired.
    pub at: Timestamp,
    /// `connection:job_id` of the job attempt an `advance`, `step-started` or `step-try` ran in.
    pub job: Option<String>,
    pub job_attempt: Option<i64>,
    /// The job's registered name, or the workflow's name.
    pub name: String,
    pub outcome: Option<String>,
    pub duration_ms: Option<i64>,
    /// The error's first line, redacted before it was stored.
    pub error_line: Option<String>,
    pub queue: Option<String>,
    pub trace_id: Option<String>,
}

/// One `spinto_worker_sightings` row. The key is (`host`, `pid`, `started_at`).
#[derive(Debug, Clone, PartialEq, Eq, laravel::db::FromRow)]
pub struct SightingRow {
    pub host: String,
    pub pid: i64,
    pub started_at: Timestamp,
    pub connection: String,
    /// The queues, in priority order, as a JSON array.
    pub queues: String,
    pub last_seen_at: Timestamp,
}
