//! The path from a native signal to the observations table, built so that recording never fails
//! or slows the job that produced the signal (C12).
//!
//! [`record`] runs inside job listeners and `tracing` callbacks, so it does no I/O: it appends to a
//! bounded in-memory buffer under a lock held for one push, and when the buffer is full it drops
//! the observation and counts it. [`flush`] runs on Spinto's tick in every server, worker and
//! ticking command, and drains the buffer into the table with idempotent inserts. A failed insert,
//! such as a missing table, drops that batch and counts it too. Drops are logged at `warn`, at most
//! once a minute.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use laravel::db::{self, values};

use super::rows::{OBSERVATIONS, ObservationRow};

/// The most observations a process holds between flushes. At the flush interval this allows
/// thousands of observations a second before any is dropped.
pub const CAPACITY: usize = 10_000;

/// Rows per insert, well within every database's limit on bound parameters.
const CHUNK: usize = 500;

/// How often a process logs that it dropped observations.
const WARN_EVERY: Duration = Duration::from_secs(60);

struct Buffer {
    rows: VecDeque<ObservationRow>,
    /// Observations dropped since the last warning.
    dropped: u64,
    /// The last insert error since the last warning.
    error: Option<String>,
    warned_at: Option<Instant>,
}

static BUFFER: Mutex<Buffer> = Mutex::new(Buffer {
    rows: VecDeque::new(),
    dropped: 0,
    error: None,
    warned_at: None,
});

fn buffer() -> std::sync::MutexGuard<'static, Buffer> {
    BUFFER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Keep an observation for the next flush, or drop and count it when the buffer is full.
pub fn record(row: ObservationRow) {
    let mut buffer = buffer();
    if buffer.rows.len() >= CAPACITY {
        buffer.dropped += 1;
        return;
    }
    buffer.rows.push_back(row);
}

/// How many observations wait for the next flush, and how many were dropped since the last
/// warning.
pub fn pending() -> (usize, u64) {
    let buffer = buffer();
    (buffer.rows.len(), buffer.dropped)
}

/// Write every buffered observation. Never fails: a batch that can't be written is dropped,
/// counted and logged, so a missing table or a database outage costs observations, not jobs.
/// Returns how many observations it wrote.
pub async fn flush() -> usize {
    let rows: Vec<ObservationRow> = buffer().rows.drain(..).collect();
    let mut written = 0;

    for chunk in rows.chunks(CHUNK) {
        let values: Vec<_> = chunk
            .iter()
            .map(|row| {
                values! {
                    kind: row.kind.as_str(),
                    subject: row.subject.as_str(),
                    part: row.part.as_str(),
                    attempt: row.attempt,
                    at: row.at,
                    job: row.job.as_deref(),
                    job_attempt: row.job_attempt,
                    name: row.name.as_str(),
                    outcome: row.outcome.as_deref(),
                    duration_ms: row.duration_ms,
                    error_line: row.error_line.as_deref(),
                    queue: row.queue.as_deref(),
                    trace_id: row.trace_id.as_deref(),
                }
            })
            .collect();
        match db::table(OBSERVATIONS).insert_or_ignore(values).await {
            Ok(_) => written += chunk.len(),
            Err(error) => {
                let mut buffer = buffer();
                buffer.dropped += chunk.len() as u64;
                // The error quotes the statement, which runs to tens of kilobytes for a full chunk.
                buffer.error = Some(error.to_string().chars().take(300).collect());
            }
        }
    }
    warn_about_drops();

    written
}

/// Log the observations dropped since the last warning, at most once per [`WARN_EVERY`].
fn warn_about_drops() {
    let (dropped, error) = {
        let mut buffer = buffer();
        let quiet = buffer
            .warned_at
            .is_some_and(|warned| warned.elapsed() < WARN_EVERY);
        if buffer.dropped == 0 || quiet {
            return;
        }
        buffer.warned_at = Some(Instant::now());
        (std::mem::take(&mut buffer.dropped), buffer.error.take())
    };

    match error {
        Some(error) => tracing::warn!(
            dropped,
            table = OBSERVATIONS,
            error,
            "Spinto dropped observations it couldn't write. Run `migrate` if the table is missing; \
             jobs and workflows are unaffected."
        ),
        None => tracing::warn!(
            dropped,
            capacity = CAPACITY,
            "Spinto dropped observations because more arrived between flushes than it buffers; \
             jobs and workflows are unaffected."
        ),
    }
}
