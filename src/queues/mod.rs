//! Reading what the queue runtime already keeps into `spinto.v1` records. Read-only, and Spinto
//! stores nothing here.
//!
//! - Queue depth: `QueueManager::sizes` for each configured connection's queue, marked exact or
//!   approximate by the driver's own flag, and "not reported" where the driver keeps no jobs or
//!   doesn't count them.
//! - Failed jobs: the `failed_jobs` table that `config.queue.failed` names, redacted by the
//!   reader's payload policy, with `hidden_context` removed. The `cloud` connection's failed jobs
//!   are in Laravel Cloud, so Spinto links there instead.
//! - Batches: `job_batches` and `job_batch_jobs` from `config.queue.batches`, and
//!   `laravel::queue::find_batch` for the evidence that one batch agrees with the runtime.
//!
//! `docs/queues.md` describes each record.

pub mod derive;
mod reader;
pub mod rows;

pub use reader::{
    COUNT_CAP, DEFAULT_PER_PAGE, MAX_MEMBERS, MAX_PER_PAGE, OBSERVATIONS_TABLE, Queues,
    SIZES_TIMEOUT_SECONDS,
};
