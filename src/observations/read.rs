//! The reader's methods over Spinto's own tables: job history, throughput, workers and a run's
//! attempt tree. Each reads, then hands the rows to [`derive`](super::derive).

use laravel::http::StatusCode;
use laravel::time::Timestamp;

use super::CHECK_IN_EVERY;
use super::derive::{self, retained_since};
use super::rows::{OBSERVATIONS, SIGHTINGS};
use super::store::{self, AttemptKey, AttemptQuery, MAX_GROUPS, MAX_WORKERS};
use crate::config::SpintoConfig;
use crate::contracts::evidence::ReadBound;
use crate::contracts::observations::{AttemptTree, JobAttempt, JobHistory, JobThroughput, Workers};
use crate::contracts::{
    Activity, AttemptOutcome, CheckOutcome, EntryKind, EvidenceCheck, Known, Paginated, Provenance,
    RunDetail, Source,
};
use crate::cursor;
use crate::workflows::reader::{
    DEFAULT_PER_PAGE, DURATION_SAMPLE, MAX_PER_PAGE, sampled_durations, since,
};
use crate::workflows::redaction::{Names, redact_text};
use crate::workflows::{Reader, ReaderError, facts};

/// The filters of the job history, as an agent or a page passes them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JobFilters {
    /// A job's registered name, such as `laravel.workflow.advance.v1`.
    pub name: Option<String>,
    pub queue: Option<String>,
    /// An outcome the queue reports, such as `succeeded` or `failed`.
    pub outcome: Option<String>,
    /// `1h`, `24h`, `7d`, `30d` or `all`.
    pub range: Option<String>,
    /// The previous page's `nextCursor`.
    pub cursor: Option<String>,
    pub per_page: Option<u32>,
}

fn given(value: Option<&String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// The bounds that cut something.
fn cut(bounds: impl IntoIterator<Item = ReadBound>) -> impl Iterator<Item = ReadBound> {
    bounds.into_iter().filter(|bound| bound.reason.is_some())
}

/// Whether the default connection can send `at` back to the database as it is stored. One whose
/// `time_precision` was lowered after the observation was written drops the rest of the time.
fn carries(at: Timestamp) -> bool {
    let database = &laravel::config().database;
    let precision = database
        .connections
        .get(&database.default)
        .map_or(6, |connection| u32::from(connection.time_precision.min(6)));

    at.as_microsecond() % 10_i64.pow(6 - precision) == 0
}

/// Why the job history can't be paged past a time the connection can't send.
pub(crate) const COARSE: &str = "the database connection's `time_precision` is lower than these attempts' times were stored with, so Spinto can't go on from one of them without losing attempts; set it back to 6 (`DB_TIME_PRECISION` for the default connection) to page through them";

/// The trace viewer URL template and how many days observations are kept.
fn settings() -> (Option<String>, u64) {
    laravel::config()
        .get::<SpintoConfig>()
        .map_or((None, 7), |settings| {
            (settings.trace_url.clone(), settings.retention_days)
        })
}

/// Spinto's own tables couldn't be read, most likely because its migrations haven't run. It travels
/// inside a [`laravel::Error`]; the cause is in the application's log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error(
    "Spinto couldn't read its observation tables; run `migrate` if they are missing, and see the application's log for the error"
)]
pub struct Unreadable;

/// A failed read of Spinto's tables, logged here with its cause.
fn unreadable(error: laravel::Error) -> laravel::Error {
    tracing::warn!(error = %error, "Spinto couldn't read its observation tables");

    laravel::Error::new(StatusCode::SERVICE_UNAVAILABLE, Unreadable)
}

fn provenance(table: &str, key: Option<String>, read_at: Timestamp) -> Provenance {
    Provenance {
        source: Source::Observation,
        store: "spinto".into(),
        connection: None,
        table: Some(table.to_owned()),
        key,
        read_at,
    }
}

impl Reader {
    /// Everything Spinto observed of one job, by `connection:job_id`. `None` when it observed
    /// nothing of it.
    pub async fn job(&self, job: &str) -> laravel::Result<Option<JobHistory>> {
        let job = job.trim();
        if job.is_empty() {
            return Ok(None);
        }
        let now = self.now();
        let found = store::for_job(job).await.map_err(unreadable)?;
        let (template, _) = settings();
        let mut history = derive::job_history(
            job,
            &found.rows,
            template.as_deref(),
            &Self::policy(),
            provenance(OBSERVATIONS, Some(format!("subject={job}")), now),
        );
        if let Some(history) = &mut history {
            history
                .bounds
                .extend(cut([found.bound("observations", "the job")]));
        }

        Ok(history)
    }

    /// Job attempts that ended, newest first. Every attempt in the table when the first page was
    /// read is on exactly one page, as long as it is still there when its page is read and the
    /// range still reaches it. An attempt the observer writes later is on the page its time
    /// belongs to, if that page is still to come.
    pub async fn job_attempts(
        &self,
        filters: &JobFilters,
    ) -> laravel::Result<Paginated<JobAttempt>> {
        let now = self.now();
        let per_page = filters
            .per_page
            .unwrap_or(DEFAULT_PER_PAGE)
            .clamp(1, MAX_PER_PAGE);
        let range = given(filters.range.as_ref());
        let since = match range.as_deref() {
            Some(range) => since(range, now)?,
            None => None,
        };
        let after = given(filters.cursor.as_ref())
            .map(|cursor| {
                cursor::decode::<AttemptKey>(&cursor, |(at, job, _)| {
                    *at >= Timestamp::UNIX_EPOCH && !job.contains('\0')
                })
            })
            .transpose()?;
        if after.as_ref().is_some_and(|(at, _, _)| !carries(*at)) {
            return Err(ReaderError::InvalidFilter(COARSE.into()).into_error());
        }
        let query = AttemptQuery {
            name: given(filters.name.as_ref()),
            queue: given(filters.queue.as_ref()),
            outcome: given(filters.outcome.as_ref()),
            since,
            after,
            limit: u64::from(per_page) + 1,
        };
        // Job names show through the value patterns, so a name they'd change matches nothing:
        // otherwise the filter would confirm a guess at a credential the list hides.
        let mut attempts = if query
            .name
            .as_deref()
            .is_some_and(|name| redact_text(name) != name)
        {
            Vec::new()
        } else {
            store::job_attempts(&query).await.map_err(unreadable)?
        };
        // The rows say where the next page starts, never the records made from them.
        let mut bounds = Vec::new();
        let next_cursor = if attempts.len() > per_page as usize {
            attempts.truncate(per_page as usize);
            let last = attempts.last().filter(|last| carries(last.at));
            if last.is_none() {
                bounds.push(ReadBound::cut(
                    "jobAttempts",
                    "Job attempts",
                    u64::from(per_page),
                    u64::from(per_page),
                    Known::unknown("Spinto didn't count them"),
                    format!("There are older ones, but {COARSE}."),
                ));
            }
            last.map(|last| cursor::encode(&(last.at, &last.subject, last.attempt)))
        } else {
            None
        };
        let around = store::around(&attempts).await.map_err(unreadable)?;
        let (template, _) = settings();

        Ok(Paginated {
            items: derive::job_attempt_list(
                &attempts,
                &around.rows,
                template.as_deref(),
                &Self::policy(),
            ),
            per_page,
            next_cursor,
            total: Known::unsupported(
                "Spinto doesn't count job attempts; follow nextCursor to page through them",
            ),
            bounds: bounds
                .into_iter()
                .chain(cut([around.bound("observations", "this page's jobs")]))
                .collect(),
        })
    }

    /// How many job attempts ended within `range`, by name and outcome, and how long they took.
    pub async fn job_throughput(&self, range: &str) -> laravel::Result<JobThroughput> {
        let range = match range.trim() {
            "" => "24h",
            range => range,
        };
        let now = self.now();
        let (_, retention_days) = settings();
        let retained = retained_since(now, retention_days);
        let asked = since(range, now)?;
        let clipped = asked.is_none_or(|asked| asked < retained);
        let since = if clipped {
            retained
        } else {
            asked.unwrap_or(retained)
        };

        let (mut counts, names_cut) = store::attempt_counts(Some(since))
            .await
            .map_err(unreadable)?;
        let durations = store::attempt_durations(Some(since), DURATION_SAMPLE + 1)
            .await
            .map_err(unreadable)?;
        if names_cut {
            // Names the value patterns change can show alike, and the others may not be among these.
            counts.retain(|(name, _, _)| redact_text(name) == *name);
        }

        let mut throughput = derive::throughput(
            range,
            since,
            now,
            &counts,
            &durations,
            usize::try_from(DURATION_SAMPLE).unwrap_or(usize::MAX),
            clipped,
        );
        if durations.len() as u64 > DURATION_SAMPLE {
            throughput.bounds.push(sampled_durations("job attempts"));
        }
        // The numbers over every job stay exact: they're counted apart from the jobs.
        if names_cut {
            let totals = store::outcome_counts(Some(since))
                .await
                .map_err(unreadable)?;
            throughput.by_outcome = totals
                .into_iter()
                .map(|(outcome, attempts)| (outcome, u64::try_from(attempts).unwrap_or(0)))
                .collect();
            throughput.attempts = throughput.by_outcome.values().sum();
            throughput.per_minute = derive::rate(throughput.attempts, since, now).1;
            throughput.bounds.push(ReadBound::cut(
                "jobNames",
                "Jobs by name",
                MAX_GROUPS,
                throughput.jobs.len() as u64,
                Known::unknown("Spinto didn't count them"),
                format!("The {MAX_GROUPS} jobs with the most attempts are listed, each with all of its attempts. A job whose name the payload policy changes isn't. The totals count every job's."),
            ));
        }

        Ok(throughput)
    }

    /// The queue workers that checked in, most recently seen first.
    pub async fn workers(&self) -> laravel::Result<Workers> {
        let now = self.now();
        let mut rows = store::sightings().await.map_err(unreadable)?;
        let more = rows.len() as u64 > MAX_WORKERS;
        rows.truncate(MAX_WORKERS as usize);

        Ok(Workers {
            check_in_seconds: CHECK_IN_EVERY.as_secs(),
            workers: rows
                .iter()
                .map(|row| derive::worker(row, now, CHECK_IN_EVERY))
                .collect(),
            provenance: provenance(SIGHTINGS, None, now),
            bounds: more
                .then(|| {
                    ReadBound::cut(
                        "workers",
                        "Workers",
                        MAX_WORKERS,
                        MAX_WORKERS,
                        Known::unknown("Spinto didn't count them"),
                        format!(
                            "The {MAX_WORKERS} workers seen last are listed. Others weren't read."
                        ),
                    )
                })
                .into_iter()
                .collect(),
        })
    }

    /// One run's observed job attempts, advances and step tries, nested. `None` when neither the
    /// store nor Spinto's observations know the run.
    pub async fn attempt_tree(&self, run_id: &str) -> laravel::Result<Option<AttemptTree>> {
        let (detail, mut names) = match self.run_and_names(run_id).await? {
            Some((detail, names)) => (Some(detail), names),
            None => (None, Names::default()),
        };
        let id = detail
            .as_ref()
            .map_or_else(|| run_id.trim().to_owned(), |detail| detail.run.id.clone());
        let (of_run, of_jobs) = store::for_run(&id).await.map_err(unreadable)?;
        let cuts: Vec<String> = cut([
            of_run.bound("observations", "the run"),
            of_jobs.bound("jobObservations", "the jobs that advanced it"),
        ])
        .filter_map(|bound| Some(format!("{}: {}", bound.label, bound.reason?)))
        .collect();
        let mut rows = [of_run.rows, of_jobs.rows].concat();
        if detail.is_none() && rows.is_empty() {
            return Ok(None);
        }
        derive::show_steps(&mut rows, &mut names);
        let now = self.now();
        let lease_lapsed = detail
            .as_ref()
            .is_some_and(|detail| detail.run.activity == Activity::LeaseLapsed);
        let tries = derive::tries(&id, &rows, lease_lapsed);

        let missed = detail
            .iter()
            .flat_map(|detail| &detail.entries)
            .filter(|entry| entry.kind == EntryKind::Step)
            .flat_map(|entry| {
                entry
                    .attempts
                    .iter()
                    .filter(|attempt| {
                        attempt.source == Source::Derived
                            && attempt.outcome == AttemptOutcome::Failed
                    })
                    .map(|attempt| {
                        format!(
                            "{} try {}: the runtime counted it, and Spinto has no observation of it.",
                            entry.name, attempt.number
                        )
                    })
            });
        let gaps = cuts.into_iter().chain(missed).collect();
        let (template, _) = settings();

        Ok(Some(derive::attempt_tree(
            &id,
            &rows,
            &tries,
            gaps,
            template.as_deref(),
            &Self::policy(),
            provenance(OBSERVATIONS, Some(format!("subject={id}")), now),
        )))
    }
}

/// Merge what Spinto observed of a run into its detail, and say what was merged. A run detail never
/// fails over Spinto's own tables: when they can't be read, the check says so and the detail shows
/// what the store keeps.
pub(crate) async fn observe(detail: &mut RunDetail, names: &mut Names) -> EvidenceCheck {
    let (_, retention_days) = settings();
    match store::for_run(&detail.run.id).await {
        Ok((of_run, of_jobs)) => {
            let bounds = [
                of_run.bound("observations", "the run"),
                of_jobs.bound("jobObservations", "the jobs that advanced it"),
            ];
            let mut rows = [of_run.rows, of_jobs.rows].concat();
            derive::show_steps(&mut rows, names);
            // Without a job to ask about, nothing was read and there is no limit to state.
            for bound in bounds.into_iter().filter(|bound| bound.limit != Some(0)) {
                detail.facts.evidence.bound(bound, Source::Observation);
            }
            derive::observe(detail, &rows, retention_days, &Reader::policy())
        }
        Err(error) => {
            tracing::warn!(error = %error, "Spinto couldn't read its observation tables");
            detail.facts.evidence.gap(facts::unreadable(
                &format!("`{OBSERVATIONS}`"),
                "Run `migrate` if the table is missing. Earlier tries' errors and times, and tries a stopped worker cut short, aren't shown.",
                Source::Observation,
            ));
            detail.facts.observation.detail = format!(
                "Spinto couldn't read `{OBSERVATIONS}`, so it can't tell what it observed of the run."
            );

            EvidenceCheck {
                id: "observations".into(),
                label: "Spinto's observations".into(),
                outcome: CheckOutcome::Blocked,
                detail: format!(
                    "Spinto couldn't read `{OBSERVATIONS}`, so the tries and the timeline show only what the store keeps. Run `migrate` if the table is missing; the application's log has the error."
                ),
                source: Source::Observation,
            }
        }
    }
}
