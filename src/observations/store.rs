//! Reading Spinto's own tables. Every query here is a `select`, bounded by a `limit`.

use std::collections::BTreeSet;

use laravel::db::{self, Builder, col};
use laravel::time::Timestamp;

use super::rows::{
    ADVANCE, JOB_ATTEMPT, JOB_FAILED, OBSERVATIONS, ObservationRow, SIGHTINGS, SightingRow,
};
use crate::contracts::Known;
use crate::contracts::evidence::ReadBound;

/// The most observations one run, one job or one page of job attempts reads.
pub const MAX_ROWS: u64 = 5_000;

/// The most groups, a job name with an outcome, that the throughput counts.
pub const MAX_GROUPS: u64 = 1_000;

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

const SIGHTING_COLUMNS: [&str; 6] = [
    "host",
    "pid",
    "started_at",
    "connection",
    "queues",
    "last_seen_at",
];

/// Spinto's own tables, each with the columns the queries here select. The schema check expects
/// these and has no list of its own, so a new table or column is added here only.
pub(crate) const TABLES: [(&str, &[&str]); 2] =
    [(OBSERVATIONS, &COLUMNS), (SIGHTINGS, &SIGHTING_COLUMNS)];

fn observations() -> Builder {
    db::table(OBSERVATIONS)
}

async fn rows(query: Builder) -> laravel::Result<Vec<ObservationRow>> {
    query.select(COLUMNS).get().await
}

/// Rows a limit may have cut. The ones left are the newest, because they say how things stand.
#[derive(Debug, Default)]
pub struct Newest {
    /// Oldest first.
    pub rows: Vec<ObservationRow>,
    pub limit: u64,
    pub cut: bool,
}

impl Newest {
    /// The newest [`MAX_ROWS`] of a query.
    async fn of(query: Builder) -> laravel::Result<Self> {
        let mut found = rows(query.order_by(col("at").desc()).limit(MAX_ROWS + 1)).await?;
        let cut = found.len() as u64 > MAX_ROWS;
        found.truncate(MAX_ROWS as usize);
        found.reverse();

        Ok(Self {
            rows: found,
            limit: MAX_ROWS,
            cut,
        })
    }

    fn extend(&mut self, other: Self) {
        self.rows.extend(other.rows);
        self.limit += other.limit;
        self.cut |= other.cut;
    }

    /// What the limit left out, when it did.
    pub fn bound(&self, id: &str, whose: &str) -> ReadBound {
        let label = format!("Observations of {whose}");
        let read = self.rows.len() as u64;
        if !self.cut {
            return ReadBound::complete(id, &label, self.limit, read);
        }

        ReadBound::cut(
            id,
            &label,
            self.limit,
            read,
            Known::unknown("Spinto didn't count them"),
            format!("Spinto reads the newest {MAX_ROWS}. Older ones weren't read."),
        )
        .window("the newest observations")
    }
}

/// The `job-attempt` and `job-failed` observations of the given jobs.
async fn settled(jobs: &BTreeSet<String>) -> laravel::Result<Newest> {
    let jobs: Vec<&String> = jobs.iter().collect();
    let mut found = Newest::default();
    for chunk in jobs.chunks(CHUNK) {
        found.extend(
            Newest::of(
                observations()
                    .filter(col("kind").is_in([JOB_ATTEMPT, JOB_FAILED]))
                    .filter(col("subject").is_in(chunk.to_vec())),
            )
            .await?,
        );
    }

    Ok(found)
}

/// One run's observations, then the `job-attempt` and `job-failed` observations of the jobs that
/// advanced it.
pub async fn for_run(run_id: &str) -> laravel::Result<(Newest, Newest)> {
    let found = Newest::of(observations().filter(col("subject").eq(run_id))).await?;
    let jobs: BTreeSet<String> = found
        .rows
        .iter()
        .filter_map(|row| row.job.clone())
        .collect();
    let jobs = settled(&jobs).await?;

    Ok((found, jobs))
}

/// One job's observations, and those of the advances and step tries that ran in it.
pub async fn for_job(job: &str) -> laravel::Result<Newest> {
    Newest::of(observations().filter(col("subject").eq(job) | col("job").eq(job))).await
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

/// What else Spinto observed of the given attempts' jobs: their other attempts, the errors they
/// failed for good with, and the advances that ran inside them.
pub async fn around(attempts: &[ObservationRow]) -> laravel::Result<Newest> {
    let jobs: BTreeSet<String> = attempts.iter().map(|row| row.subject.clone()).collect();
    let mut found = settled(&jobs).await?;
    let jobs: Vec<&String> = jobs.iter().collect();
    for chunk in jobs.chunks(CHUNK) {
        found.extend(
            Newest::of(
                observations()
                    .filter(col("kind").eq(ADVANCE))
                    .filter(col("job").is_in(chunk.to_vec())),
            )
            .await?,
        );
    }

    Ok(found)
}

/// Job attempts since `since`, counted by job name and outcome, and whether there are more names than
/// the [`MAX_GROUPS`] with the most attempts, which these are. Each name has every outcome it had.
pub async fn attempt_counts(
    since: Option<Timestamp>,
) -> laravel::Result<(Vec<(String, String, i64)>, bool)> {
    let attempts = || {
        observations()
            .filter(col("kind").eq(JOB_ATTEMPT))
            .when_some(since, |q, since| q.filter(col("at").ge(since)))
    };
    let mut names: Vec<(String, i64)> = attempts()
        .select(("name", col("*").count().alias("attempts")))
        .group_by(["name"])
        .order_by(col("attempts").desc())
        .order_by("name")
        .limit(MAX_GROUPS + 1)
        .get()
        .await?;
    let more = names.len() as u64 > MAX_GROUPS;
    names.truncate(MAX_GROUPS as usize);
    let names: Vec<String> = names.into_iter().map(|(name, _)| name).collect();
    let counts = attempts()
        .filter(col("name").is_in(names))
        .select(("name", "outcome", col("*").count().alias("attempts")))
        .group_by(["name", "outcome"])
        .get()
        .await?;

    Ok((counts, more))
}

/// Job attempts since `since`, counted by outcome alone.
pub async fn outcome_counts(since: Option<Timestamp>) -> laravel::Result<Vec<(String, i64)>> {
    observations()
        .filter(col("kind").eq(JOB_ATTEMPT))
        .when_some(since, |q, since| q.filter(col("at").ge(since)))
        .select(("outcome", col("*").count().alias("attempts")))
        .group_by(["outcome"])
        .limit(MAX_GROUPS)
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

/// Every worker's latest check-in, most recently seen first: at most one more than [`MAX_WORKERS`].
pub async fn sightings() -> laravel::Result<Vec<SightingRow>> {
    db::table(SIGHTINGS)
        .select(SIGHTING_COLUMNS)
        .order_by(col("last_seen_at").desc())
        .limit(MAX_WORKERS + 1)
        .get()
        .await
}
