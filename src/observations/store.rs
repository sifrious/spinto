//! Reading Spinto's own tables. Every query here is a `select`, bounded by a `limit`.

use std::collections::BTreeSet;

use laravel::db::{self, Builder, col};
use laravel::time::Timestamp;

use super::rows::{
    ADVANCE, JOB_ATTEMPT, JOB_FAILED, OBSERVATIONS, ObservationRow, SIGHTINGS, SightingRow,
};

/// The most observations one run, one job or one page of job attempts reads.
pub const MAX_ROWS: u64 = 5_000;

/// The most worker check-ins the workers list reads.
pub const MAX_WORKERS: u64 = 500;

/// How many keys one `in (…)` list holds.
const CHUNK: usize = 200;

const COLUMNS: [&str; 13] = [
    "kind",
    "subject",
    "part",
    "attempt",
    "at",
    "job",
    "job_attempt",
    "name",
    "outcome",
    "duration_ms",
    "error_line",
    "queue",
    "trace_id",
];

fn observations() -> Builder {
    db::table(OBSERVATIONS)
}

async fn rows(query: Builder) -> laravel::Result<Vec<ObservationRow>> {
    query.select(COLUMNS).get().await
}

/// The `job-attempt` and `job-failed` observations of the given jobs.
async fn settled(jobs: &BTreeSet<String>) -> laravel::Result<Vec<ObservationRow>> {
    let jobs: Vec<&String> = jobs.iter().collect();
    let mut found = Vec::new();
    for chunk in jobs.chunks(CHUNK) {
        found.extend(
            rows(
                observations()
                    .filter(col("kind").is_in([JOB_ATTEMPT, JOB_FAILED]))
                    .filter(col("subject").is_in(chunk.to_vec()))
                    .order_by("at")
                    .limit(MAX_ROWS),
            )
            .await?,
        );
    }

    Ok(found)
}

/// One run's observations, and the `job-attempt` and `job-failed` observations of the jobs that
/// advanced it, oldest first.
pub async fn for_run(run_id: &str) -> laravel::Result<Vec<ObservationRow>> {
    let mut found = rows(
        observations()
            .filter(col("subject").eq(run_id))
            .order_by("at")
            .limit(MAX_ROWS),
    )
    .await?;
    let jobs: BTreeSet<String> = found.iter().filter_map(|row| row.job.clone()).collect();
    found.extend(settled(&jobs).await?);

    Ok(found)
}

/// One job's observations, and those of the advances and step tries that ran in it, oldest first.
pub async fn for_job(job: &str) -> laravel::Result<Vec<ObservationRow>> {
    rows(
        observations()
            .filter(col("subject").eq(job) | col("job").eq(job))
            .order_by("at")
            .limit(MAX_ROWS),
    )
    .await
}

/// Which job names to list, and from where.
#[derive(Debug, Clone, Default)]
pub struct AttemptQuery {
    pub name: Option<String>,
    pub queue: Option<String>,
    pub outcome: Option<String>,
    pub since: Option<Timestamp>,
    /// Only attempts after this one in the list's order: the previous page's last.
    pub after: Option<AttemptKey>,
    pub limit: u64,
}

/// Where a job attempt stands in the job history: when it ended, its job, then its number. The
/// table's key is (`kind`, `subject`, `part`, `attempt`, `at`) and `part` is empty for every
/// `job-attempt`, so no two attempts have the same one.
pub type AttemptKey = (Timestamp, String, i64);

/// Job attempts newest first. Attempts that ended at the same time are ordered by job, then by
/// attempt number, both descending, as the database compares them.
pub async fn job_attempts(query: &AttemptQuery) -> laravel::Result<Vec<ObservationRow>> {
    rows(
        observations()
            .filter(col("kind").eq(JOB_ATTEMPT))
            .when_some(query.name.clone(), |q, name| q.filter(col("name").eq(name)))
            .when_some(query.queue.clone(), |q, queue| {
                q.filter(col("queue").eq(queue))
            })
            .when_some(query.outcome.clone(), |q, outcome| {
                q.filter(col("outcome").eq(outcome))
            })
            .when_some(query.since, |q, since| q.filter(col("at").ge(since)))
            // The order's own predicate. `at <= ?` outside the `or` lets the index on `at` bound it.
            .when_some(query.after.clone(), |q, (at, job, attempt)| {
                let tied = col("subject").lt(job.as_str())
                    | (col("subject").eq(job.as_str()) & col("attempt").lt(attempt));
                q.filter(col("at").le(at) & (col("at").lt(at) | tied))
            })
            .order_by(col("at").desc())
            .order_by(col("subject").desc())
            .order_by(col("attempt").desc())
            .limit(query.limit.min(MAX_ROWS)),
    )
    .await
}

/// The advances that ran inside the given job attempts.
pub async fn advances_in(attempts: &[ObservationRow]) -> laravel::Result<Vec<ObservationRow>> {
    let jobs: Vec<&String> = attempts
        .iter()
        .map(|row| &row.subject)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut found = Vec::new();
    for chunk in jobs.chunks(CHUNK) {
        found.extend(
            rows(
                observations()
                    .filter(col("kind").eq(ADVANCE))
                    .filter(col("job").is_in(chunk.to_vec()))
                    .limit(MAX_ROWS),
            )
            .await?,
        );
    }

    Ok(found)
}

/// Job attempts since `since`, counted by job name and outcome.
pub async fn attempt_counts(
    since: Option<Timestamp>,
) -> laravel::Result<Vec<(String, String, i64)>> {
    observations()
        .filter(col("kind").eq(JOB_ATTEMPT))
        .when_some(since, |q, since| q.filter(col("at").ge(since)))
        .select(("name", "outcome", col("*").count().alias("attempts")))
        .group_by(["name", "outcome"])
        .limit(1_000)
        .get()
        .await
}

/// The job names and durations of the newest `sample` job attempts since `since`.
pub async fn attempt_durations(
    since: Option<Timestamp>,
    sample: u64,
) -> laravel::Result<Vec<(String, i64)>> {
    observations()
        .filter(col("kind").eq(JOB_ATTEMPT))
        .filter(col("duration_ms").is_not_null())
        .when_some(since, |q, since| q.filter(col("at").ge(since)))
        .select(["name", "duration_ms"])
        .order_by(col("at").desc())
        .limit(sample)
        .get()
        .await
}

/// Every worker's latest check-in, most recently seen first.
pub async fn sightings() -> laravel::Result<Vec<SightingRow>> {
    db::table(SIGHTINGS)
        .select([
            "host",
            "pid",
            "started_at",
            "connection",
            "queues",
            "last_seen_at",
        ])
        .order_by(col("last_seen_at").desc())
        .limit(MAX_WORKERS)
        .get()
        .await
}
