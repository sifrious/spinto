//! The rows Spinto reads from the queue's own tables, as plain data. Every timestamp is UTC, as
//! the runtime writes it.

use laravel::time::Timestamp;

/// A `failed_jobs` row.
#[derive(Debug, Clone, PartialEq, Eq, laravel::db::FromRow)]
pub struct FailedRow {
    pub id: i64,
    pub job_id: String,
    pub connection: String,
    pub queue: String,
    pub payload: String,
    pub error: String,
    pub failed_at: Timestamp,
}

/// The `failed_jobs` columns Spinto reads, in [`FailedRow`]'s order.
pub const FAILED_COLUMNS: [&str; 7] = [
    "id",
    "job_id",
    "connection",
    "queue",
    "payload",
    "error",
    "failed_at",
];

/// A `job_batches` row.
#[derive(Debug, Clone, PartialEq, Eq, laravel::db::FromRow)]
pub struct BatchRow {
    pub id: String,
    pub name: Option<String>,
    pub total_jobs: i64,
    pub pending_jobs: i64,
    pub failed_jobs: i64,
    /// The batch's encoded callbacks and settings. Spinto reads `allow_failures` from it, nothing else.
    pub options: String,
    pub created_at: Timestamp,
    pub cancelled_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
}

/// The `job_batches` columns Spinto reads, in [`BatchRow`]'s order.
pub const BATCH_COLUMNS: [&str; 9] = [
    "id",
    "name",
    "total_jobs",
    "pending_jobs",
    "failed_jobs",
    "options",
    "created_at",
    "cancelled_at",
    "finished_at",
];

/// The `job_batch_jobs` columns Spinto reads.
pub const MEMBER_COLUMNS: [&str; 3] = ["batch_id", "job_id", "status"];

/// A configured connection and the queue Spinto asks its driver about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueTarget {
    pub connection: String,
    pub driver: String,
    pub queue: String,
    pub is_default: bool,
}
