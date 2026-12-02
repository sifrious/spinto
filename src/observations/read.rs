//! The reader's methods over Spinto's own tables: job history, throughput, workers and a run's
//! attempt tree. Each reads, then hands the rows to [`derive`](super::derive).

use laravel::http::StatusCode;
use laravel::time::Timestamp;

use super::CHECK_IN_EVERY;
use super::derive::{self, retained_since};
use super::rows::{OBSERVATIONS, SIGHTINGS};
use super::store::{self, AttemptKey, AttemptQuery};
use crate::config::SpintoConfig;
use crate::contracts::observations::{AttemptTree, JobAttempt, JobHistory, JobThroughput, Workers};
use crate::contracts::{
    Activity, AttemptOutcome, CheckOutcome, EntryKind, EvidenceCheck, Known, Paginated, Provenance,
    RunDetail, Source,
};
use crate::cursor;
use crate::workflows::Reader;
use crate::workflows::reader::{DEFAULT_PER_PAGE, DURATION_SAMPLE, MAX_PER_PAGE, since};
use crate::workflows::redaction::{Names, redact_text};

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
        let rows = store::for_job(job).await.map_err(unreadable)?;
        let (template, _) = settings();

        Ok(derive::job_history(
            job,
            &rows,
            template.as_deref(),
            &Self::policy(),
            provenance(OBSERVATIONS, Some(format!("subject={job}")), now),
        ))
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
            .map(|cursor| cursor::decode::<AttemptKey>(&cursor))
            .transpose()?;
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
        let next_cursor = if attempts.len() > per_page as usize {
            attempts.truncate(per_page as usize);
            attempts
                .last()
                .map(|last| cursor::encode(&(last.at, &last.subject, last.attempt)))
        } else {
            None
        };
        let advances = store::advances_in(&attempts).await.map_err(unreadable)?;
        let (template, _) = settings();

        Ok(Paginated {
            items: derive::job_attempt_list(
                &attempts,
                &advances,
                template.as_deref(),
                &Self::policy(),
            ),
            per_page,
            next_cursor,
            total: Known::unsupported(
                "Spinto doesn't count job attempts; follow nextCursor to page through them",
            ),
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

        let counts = store::attempt_counts(Some(since))
            .await
            .map_err(unreadable)?;
        let durations = store::attempt_durations(Some(since), DURATION_SAMPLE)
            .await
            .map_err(unreadable)?;

        Ok(derive::throughput(
            range,
            since,
            now,
            &counts,
            &durations,
            usize::try_from(DURATION_SAMPLE).unwrap_or(usize::MAX),
            clipped,
        ))
    }

    /// The queue workers that checked in, most recently seen first.
    pub async fn workers(&self) -> laravel::Result<Workers> {
        let now = self.now();
        let rows = store::sightings().await.map_err(unreadable)?;

        Ok(Workers {
            check_in_seconds: CHECK_IN_EVERY.as_secs(),
            workers: rows
                .iter()
                .map(|row| derive::worker(row, now, CHECK_IN_EVERY))
                .collect(),
            provenance: provenance(SIGHTINGS, None, now),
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
        let mut rows = store::for_run(&id).await.map_err(unreadable)?;
        if detail.is_none() && rows.is_empty() {
            return Ok(None);
        }
        derive::show_steps(&mut rows, &mut names);
        let now = self.now();
        let lease_lapsed = detail
            .as_ref()
            .is_some_and(|detail| detail.run.activity == Activity::LeaseLapsed);
        let tries = derive::tries(&id, &rows, lease_lapsed);

        let gaps = detail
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
            })
            .collect();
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
        Ok(mut rows) => {
            derive::show_steps(&mut rows, names);
            derive::observe(detail, &rows, retention_days, &Reader::policy())
        }
        Err(error) => {
            tracing::warn!(error = %error, "Spinto couldn't read its observation tables");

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
