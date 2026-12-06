//! Pure functions from observation and check-in rows to `spinto.v1` records. No I/O and no clock:
//! the caller passes `now` in.

use std::collections::BTreeMap;
use std::time::Duration;

use laravel::time::Timestamp;

use super::rows::{
    ADVANCE, JOB_ATTEMPT, JOB_FAILED, ObservationRow, RUN_ENDED, STEP_STARTED, STEP_TRY,
    SightingRow,
};
use crate::contracts::evidence::{Completeness, ObservationAvailability};
use crate::contracts::observations::{
    AttemptTree, JobAttempt, JobHistory, JobNameThroughput, JobThroughput, RunJobLink, TraceLink,
    TreeAdvance, TreeJobAttempt, TreeStepTry, Worker, WorkerLiveness,
};
use crate::contracts::{
    Activity, Attempt, AttemptOutcome, CheckOutcome, EarlierEvent, EntryKind, EntryStatus,
    ErrorRecord, EvidenceCheck, Known, Provenance, RunDetail, Source, TimelineEvent, TimelineKind,
};
use crate::workflows::derive::duration_ms;
use crate::workflows::reader::duration_stats;
use crate::workflows::redaction::{Names, PayloadPolicy, redact_text};

/// Why a record has no trace link: the host exported no trace.
pub const NO_TRACE: &str =
    "Tracing isn't configured: the application exported no trace for this, so it has no trace ID.";

const NO_VIEWER: &str = "Tracing isn't configured: set SPINTO_TRACE_URL to a trace viewer's URL with `{trace_id}` in it.";

const NO_PLACEHOLDER: &str =
    "Tracing isn't configured: SPINTO_TRACE_URL has no `{trace_id}` placeholder.";

const NO_OUTCOME: &str = "No outcome was observed: the worker stopped before it settled this attempt, or the attempt is still running.";

const UNOBSERVED_ATTEMPT: &str = "Spinto has no observation of this attempt: it ran before Spinto was installed or before the retention window, the observer missed it, or it is older than the observations this read reached.";

/// When retention starts: `days` days before `now`, and at least one.
pub fn retained_since(now: Timestamp, days: u64) -> Timestamp {
    let days = i64::try_from(days.max(1)).unwrap_or(i64::MAX);
    let micros = now
        .as_microsecond()
        .saturating_sub(days.saturating_mul(86_400_000_000));

    Timestamp::from_microsecond(micros).unwrap_or(Timestamp::MIN)
}

fn plus(at: Timestamp, duration: Duration) -> Timestamp {
    let micros = i64::try_from(duration.as_micros()).unwrap_or(i64::MAX);
    Timestamp::from_microsecond(at.as_microsecond().saturating_add(micros))
        .unwrap_or(Timestamp::MAX)
}

fn minus_ms(at: Timestamp, ms: i64) -> Timestamp {
    Timestamp::from_microsecond(at.as_microsecond().saturating_sub(ms.saturating_mul(1000)))
        .unwrap_or(Timestamp::MIN)
}

/// A trace ID and its viewer link, or why there is none (R30, R31).
pub fn trace_link(trace_id: Option<&str>, template: Option<&str>) -> Known<TraceLink> {
    let Some(trace_id) = trace_id.map(str::trim).filter(|id| !id.is_empty()) else {
        return Known::unsupported(NO_TRACE);
    };
    let url = match template
        .map(str::trim)
        .filter(|template| !template.is_empty())
    {
        Some(template) if template.contains("{trace_id}") => {
            Known::value(template.replace("{trace_id}", trace_id))
        }
        Some(_) => Known::unsupported(NO_PLACEHOLDER),
        None => Known::unsupported(NO_VIEWER),
    };

    Known::value(TraceLink {
        trace_id: trace_id.to_owned(),
        url,
    })
}

/// A worker's check-in, and whether it is still seen: not once `now` is more than two check-in
/// intervals past its last check-in (R26). Its host and queue names go through the value patterns.
pub fn worker(row: &SightingRow, now: Timestamp, check_in: Duration) -> Worker {
    let not_seen_after = plus(row.last_seen_at, check_in * 2);

    Worker {
        host: redact_text(&row.host),
        pid: u32::try_from(row.pid).unwrap_or(0),
        started_at: row.started_at,
        connection: row.connection.clone(),
        queues: serde_json::from_str::<Vec<String>>(&row.queues)
            .unwrap_or_else(|_| vec![row.queues.clone()])
            .iter()
            .map(|queue| redact_text(queue))
            .collect(),
        last_seen_at: row.last_seen_at,
        liveness: if now > not_seen_after {
            WorkerLiveness::NotSeen
        } else {
            WorkerLiveness::Seen
        },
        not_seen_after,
        source: Source::Observation,
    }
}

/// Where an observed step try stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TryState {
    /// Started, its job attempt hasn't ended, and the run's lease holds.
    Running,
    /// Started, and its job attempt ended or the run's lease lapsed without the try ending.
    Interrupted,
    Succeeded,
    /// Failed, and the runtime said it will try again.
    Retrying,
    /// Failed, and no retry followed: fatal, or out of tries.
    Failed,
}

/// One step try, from its `step-started` and `step-try` observations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedTry {
    /// `step:name`.
    pub entry_id: String,
    /// `workflow.attempt`.
    pub number: u32,
    pub workflow: String,
    pub job: Option<String>,
    pub job_attempt: Option<i64>,
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    /// For an unfinished try: the first observation that showed its job attempt had ended.
    pub ended_seen_at: Option<Timestamp>,
    pub duration_ms: Option<i64>,
    pub state: TryState,
    pub error_line: Option<String>,
    pub trace_id: Option<String>,
}

impl ObservedTry {
    /// The step's name.
    pub fn name(&self) -> &str {
        self.entry_id
            .strip_prefix("step:")
            .unwrap_or(&self.entry_id)
    }

    /// When the try started, or else when it ended.
    pub fn at(&self) -> Timestamp {
        self.started_at
            .or(self.finished_at)
            .unwrap_or(Timestamp::MIN)
    }

    /// Whether the runtime counted the try: it ended.
    pub fn counted(&self) -> bool {
        matches!(
            self.state,
            TryState::Succeeded | TryState::Retrying | TryState::Failed
        )
    }
}

/// The step names in a run's observations as its journal shows them: `names`, the run's own,
/// replaces the ones that look like credentials with the same `[redacted N]` (C10).
pub fn show_steps(rows: &mut [ObservationRow], names: &mut Names) {
    for row in rows {
        if let Some(step) = row.part.strip_prefix("step:") {
            row.part = format!("step:{}", names.show(step));
        }
    }
}

fn number(attempt: i64) -> u32 {
    u32::try_from(attempt.max(0)).unwrap_or(u32::MAX)
}

/// Whether a try's start and end belong to the same try: same step, try number and job attempt.
fn same_try(start: &ObservationRow, end: &ObservationRow) -> bool {
    start.part == end.part
        && start.attempt == end.attempt
        && start.job == end.job
        && start.job_attempt == end.job_attempt
}

/// When the observations first showed that the job attempt a try started in had ended: the queue
/// settled it or a later attempt of the job, its advance ended, or something else advanced or
/// ended the run after the try started. `None` while none has.
fn attempt_ended(
    start: &ObservationRow,
    run_id: &str,
    rows: &[ObservationRow],
) -> Option<Timestamp> {
    let job = start.job.as_deref();
    let job_attempt = start.job_attempt.unwrap_or(0);
    let this_job = |other: Option<&str>| job.is_some() && other == job;

    rows.iter()
        .filter(|row| match row.kind.as_str() {
            JOB_ATTEMPT | JOB_FAILED => this_job(Some(&row.subject)) && row.attempt >= job_attempt,
            _ if row.subject != run_id => false,
            _ if this_job(row.job.as_deref()) => {
                row.job_attempt.unwrap_or(0) > job_attempt
                    || (row.kind == ADVANCE && row.job_attempt == start.job_attempt)
            }
            _ => row.at > start.at,
        })
        .map(|row| row.at)
        .min()
}

/// The step tries of one run, from its observations, in the order they started.
///
/// Each `step-try` pairs with the latest unpaired `step-started` of the same try in the same job
/// attempt. A `step-started` with no `step-try` is interrupted once its job attempt ended or the
/// run's lease lapsed (`lease_lapsed`), and running before that. `rows` must hold the run's own
/// observations and the `job-attempt` and `job-failed` observations of the jobs they ran in.
pub fn tries(run_id: &str, rows: &[ObservationRow], lease_lapsed: bool) -> Vec<ObservedTry> {
    let of_run = |kind: &str| {
        let mut found: Vec<&ObservationRow> = rows
            .iter()
            .filter(|row| row.subject == run_id && row.kind == kind)
            .collect();
        found.sort_by_key(|row| row.at);
        found
    };
    let starts = of_run(STEP_STARTED);
    let ends = of_run(STEP_TRY);
    let mut paired = vec![false; starts.len()];
    let mut tries = Vec::new();

    for end in ends {
        let start = starts
            .iter()
            .enumerate()
            .filter(|(index, start)| !paired[*index] && same_try(start, end) && start.at <= end.at)
            .map(|(index, _)| index)
            .next_back();
        if let Some(index) = start {
            paired[index] = true;
        }
        let started_at = start
            .map(|index| starts[index].at)
            .or_else(|| end.duration_ms.map(|ms| minus_ms(end.at, ms)));
        tries.push(ObservedTry {
            entry_id: end.part.clone(),
            number: number(end.attempt),
            workflow: end.name.clone(),
            job: end.job.clone(),
            job_attempt: end.job_attempt,
            started_at,
            finished_at: Some(end.at),
            ended_seen_at: None,
            duration_ms: end.duration_ms,
            state: match end.outcome.as_deref() {
                Some("succeeded") => TryState::Succeeded,
                Some("retrying") => TryState::Retrying,
                _ => TryState::Failed,
            },
            error_line: end.error_line.clone(),
            trace_id: end.trace_id.clone(),
        });
    }

    for (index, start) in starts.iter().enumerate() {
        if paired[index] {
            continue;
        }
        let ended_seen_at = attempt_ended(start, run_id, rows);
        let ended = lease_lapsed || ended_seen_at.is_some();
        tries.push(ObservedTry {
            entry_id: start.part.clone(),
            number: number(start.attempt),
            workflow: start.name.clone(),
            job: start.job.clone(),
            job_attempt: start.job_attempt,
            started_at: Some(start.at),
            finished_at: None,
            ended_seen_at,
            duration_ms: None,
            state: if ended {
                TryState::Interrupted
            } else {
                TryState::Running
            },
            error_line: None,
            trace_id: start.trace_id.clone(),
        });
    }

    tries.sort_by_key(|observed| (observed.at(), observed.number));
    tries
}

/// The tries of one entry that belong to its current row. `workflow:retry` deletes a failed
/// entry, and the rerun numbers its tries from 1 again, so tries up to the last one that failed
/// for good before the row's `started_at` belong to an earlier row. A try a killed worker cut short
/// before the row existed still belongs to it.
pub fn current_tries<'a>(
    tries: &'a [ObservedTry],
    entry_id: &str,
    started_at: Timestamp,
) -> Vec<&'a ObservedTry> {
    let of_entry: Vec<&ObservedTry> = tries
        .iter()
        .filter(|observed| observed.entry_id == entry_id)
        .collect();
    let replaced = of_entry
        .iter()
        .filter(|observed| observed.state == TryState::Failed)
        .filter_map(|observed| observed.finished_at)
        .filter(|finished| *finished < started_at)
        .max();

    of_entry
        .into_iter()
        .filter(|observed| replaced.is_none_or(|cut| observed.at() > cut))
        .collect()
}

fn error_record(line: Option<&str>, policy: &PayloadPolicy) -> Option<ErrorRecord> {
    line.map(|line| policy.error(line))
}

/// How often each job's attempts were counted from 1. `queue:retry` puts a failed job back on its
/// queue and starts its count again, so a job can have several attempts with one number, and only
/// the attempts settled before a moment say which of them it belongs to.
struct Counts<'a>(BTreeMap<&'a str, Vec<(Timestamp, i64)>>);

impl<'a> Counts<'a> {
    fn of(rows: impl IntoIterator<Item = &'a ObservationRow>) -> Self {
        let mut settled: BTreeMap<&str, Vec<(Timestamp, i64)>> = BTreeMap::new();
        for row in rows.into_iter().filter(|row| row.kind == JOB_ATTEMPT) {
            settled
                .entry(&row.subject)
                .or_default()
                .push((row.at, row.attempt));
        }
        for attempts in settled.values_mut() {
            attempts.sort_unstable();
            attempts.dedup();
        }

        Self(settled)
    }

    /// Which count, from 0, the job's attempt `attempt` was in at `at`. Numbers only grow within
    /// one, so an attempt that isn't above the last settled one started another.
    fn which(&self, job: &str, attempt: i64, at: Timestamp) -> usize {
        let before = self.0.get(job).into_iter().flatten();
        let (mut count, mut last) = (0, None);
        for number in before
            .take_while(|(ended, _)| *ended < at)
            .map(|(_, number)| *number)
            .chain([attempt])
        {
            count += usize::from(last.is_some_and(|last| number <= last));
            last = Some(number);
        }

        count
    }
}

/// One attempt of a job: the job, which count it's in, and its number in that count.
type AttemptOf = (String, usize, i64);

/// Why an attempt that failed and will be retried has no error.
const RETRIED_ERROR: &str =
    "Spinto records a job's error when the job fails for good, not when an attempt is retried.";

/// Why a job that failed for good has no error.
const LOST_ERROR: &str = "The job failed for good, and Spinto has no observation of its error: the observer missed it, it was pruned, or it is older than the observations this read reached.";

/// The job attempts the rows show, in the order each job ran them: settled ones from `job-attempt`
/// and `job-failed`, and ones known only from the advances and step tries that ran inside them.
fn attempts_by_count<'a>(
    rows: impl IntoIterator<Item = &'a ObservationRow>,
    counts: &Counts,
    template: Option<&str>,
    policy: &PayloadPolicy,
) -> BTreeMap<AttemptOf, JobAttempt> {
    let mut attempts: BTreeMap<AttemptOf, JobAttempt> = BTreeMap::new();
    let blank = |job: &str, attempt: i64| JobAttempt {
        job: job.to_owned(),
        attempt: number(attempt),
        name: Known::unknown(NO_OUTCOME),
        queue: Known::unknown(NO_OUTCOME),
        outcome: Known::unknown(NO_OUTCOME),
        finished_at: Known::unknown(NO_OUTCOME),
        duration_ms: Known::unknown(NO_OUTCOME),
        error: Known::unknown(NO_OUTCOME),
        runs: Vec::new(),
        trace: Known::unsupported(NO_TRACE),
        source: Source::Observation,
    };

    let mut sorted: Vec<&ObservationRow> = rows.into_iter().collect();
    sorted.sort_by_key(|row| (row.kind != JOB_ATTEMPT, row.at));
    for row in sorted {
        let settled = matches!(row.kind.as_str(), JOB_ATTEMPT | JOB_FAILED);
        let (job, attempt) = match (&row.job, row.job_attempt) {
            _ if settled => (&row.subject, row.attempt),
            (Some(job), Some(attempt)) => (job, attempt),
            _ => continue,
        };
        let key = (job.clone(), counts.which(job, attempt, row.at), attempt);
        let found = attempts.entry(key).or_insert_with(|| blank(job, attempt));
        match row.kind.as_str() {
            JOB_ATTEMPT => {
                found.name = Known::value(policy.text(&row.name));
                found.queue = Known::from_option(row.queue.clone(), Known::None);
                found.outcome = Known::from_option(row.outcome.clone(), Known::None);
                found.finished_at = Known::value(row.at);
                found.duration_ms = Known::from_option(row.duration_ms, Known::None);
                found.trace = trace_link(row.trace_id.as_deref(), template);
                found.error = match row.outcome.as_deref() {
                    Some("failed") => Known::unknown(LOST_ERROR),
                    Some("retrying") => Known::unsupported(RETRIED_ERROR),
                    _ => Known::None,
                };
            }
            JOB_FAILED => {
                if let Some(error) = error_record(row.error_line.as_deref(), policy) {
                    found.error = Known::value(error);
                }
                if matches!(found.name, Known::Unknown { .. }) {
                    found.name = Known::value(policy.text(&row.name));
                }
            }
            _ => {
                if !found.runs.contains(&row.subject) {
                    found.runs.push(row.subject.clone());
                }
                if matches!(found.trace, Known::Unsupported { .. }) && row.trace_id.is_some() {
                    found.trace = trace_link(row.trace_id.as_deref(), template);
                }
            }
        }
    }

    attempts
}

/// Job attempts as the job history lists them (R23): one for each `job-attempt` observation in
/// `settled`, in the same order. `around` holds everything else observed of their jobs: the other
/// attempts, the errors they failed for good with, and the advances that ran inside them.
pub fn job_attempt_list(
    settled: &[ObservationRow],
    around: &[ObservationRow],
    template: Option<&str>,
    policy: &PayloadPolicy,
) -> Vec<JobAttempt> {
    let counts = Counts::of(settled.iter().chain(around));
    let attempts = attempts_by_count(settled.iter().chain(around), &counts, template, policy);

    settled
        .iter()
        .filter_map(|row| {
            let count = counts.which(&row.subject, row.attempt, row.at);
            attempts
                .get(&(row.subject.clone(), count, row.attempt))
                .cloned()
        })
        .collect()
}

/// The job attempts that advanced runs, from the rows' advances and step tries, joined to the
/// queue's report of each attempt (R25).
pub fn links(rows: &[ObservationRow]) -> Vec<RunJobLink> {
    let counts = Counts::of(rows);
    let mut links: BTreeMap<(String, AttemptOf), (Timestamp, RunJobLink)> = BTreeMap::new();
    for row in rows {
        let (Some(job), Some(job_attempt)) = (&row.job, row.job_attempt) else {
            continue;
        };
        if !matches!(row.kind.as_str(), ADVANCE | STEP_STARTED | STEP_TRY) {
            continue;
        }
        let count = counts.which(job, job_attempt, row.at);
        let key = (row.subject.clone(), (job.clone(), count, job_attempt));
        let (first, link) = links.entry(key).or_insert_with(|| {
            (
                row.at,
                RunJobLink {
                    run_id: row.subject.clone(),
                    workflow: row.name.clone(),
                    job: job.clone(),
                    job_attempt: number(job_attempt),
                    advanced_at: Known::unknown(
                        "The advance didn't end: its worker stopped first, or it is still running.",
                    ),
                    advance_outcome: Known::unknown(
                        "The advance didn't end: its worker stopped first, or it is still running.",
                    ),
                    job_outcome: Known::unknown(NO_OUTCOME),
                    source: Source::Observation,
                },
            )
        });
        *first = (*first).min(row.at);
        if row.kind == ADVANCE {
            link.advanced_at = Known::value(row.at);
            link.advance_outcome = Known::from_option(row.outcome.clone(), Known::None);
        }
    }
    for row in rows.iter().filter(|row| row.kind == JOB_ATTEMPT) {
        let settled = (
            row.subject.clone(),
            counts.which(&row.subject, row.attempt, row.at),
            row.attempt,
        );
        for ((_, attempt), (_, link)) in &mut links {
            if *attempt == settled {
                link.job_outcome = Known::from_option(row.outcome.clone(), Known::None);
            }
        }
    }

    let mut ordered: Vec<(Timestamp, RunJobLink)> = links.into_values().collect();
    ordered.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.job_attempt.cmp(&b.1.job_attempt))
    });
    ordered.into_iter().map(|(_, link)| link).collect()
}

/// Everything observed of one job: its attempts in order, with a row for each attempt number
/// Spinto has no observation of, the error it failed for good with, and the runs it advanced
/// (R23, R25). `None` when nothing was observed.
pub fn job_history(
    job: &str,
    rows: &[ObservationRow],
    template: Option<&str>,
    policy: &PayloadPolicy,
    provenance: Provenance,
) -> Option<JobHistory> {
    let mut by_count: BTreeMap<usize, BTreeMap<i64, JobAttempt>> = BTreeMap::new();
    for ((key, count, number), attempt) in
        attempts_by_count(rows, &Counts::of(rows), template, policy)
    {
        if key == job {
            by_count.entry(count).or_default().insert(number, attempt);
        }
    }
    if by_count.is_empty() {
        return None;
    }
    for observed in by_count.values_mut() {
        let highest = observed.keys().next_back().copied().unwrap_or(0);
        for missing in 1..highest {
            observed.entry(missing).or_insert_with(|| JobAttempt {
                job: job.to_owned(),
                attempt: number(missing),
                name: Known::unknown(UNOBSERVED_ATTEMPT),
                queue: Known::unknown(UNOBSERVED_ATTEMPT),
                outcome: Known::unknown(UNOBSERVED_ATTEMPT),
                finished_at: Known::unknown(UNOBSERVED_ATTEMPT),
                duration_ms: Known::unknown(UNOBSERVED_ATTEMPT),
                error: Known::unknown(UNOBSERVED_ATTEMPT),
                runs: Vec::new(),
                trace: Known::unsupported(NO_TRACE),
                source: Source::Derived,
            });
        }
    }
    let attempts: Vec<JobAttempt> = by_count
        .into_values()
        .flat_map(BTreeMap::into_values)
        .collect();

    let failed = rows
        .iter()
        .filter(|row| row.kind == JOB_FAILED && row.subject == job)
        .max_by_key(|row| row.at)
        .map_or(Known::None, |row| {
            error_record(row.error_line.as_deref(), policy).map_or_else(
                || Known::unknown("The job failed for good, and its error wasn't recorded."),
                Known::value,
            )
        });
    let known = |field: fn(&JobAttempt) -> &Known<String>| {
        attempts
            .iter()
            .rev()
            .map(field)
            .find(|value| matches!(value, Known::Value { .. }))
            .cloned()
            .unwrap_or_else(|| Known::unknown(NO_OUTCOME))
    };

    Some(JobHistory {
        job: job.to_owned(),
        name: known(|attempt| &attempt.name),
        queue: known(|attempt| &attempt.queue),
        runs: links(rows)
            .into_iter()
            .filter(|link| link.job == job)
            .collect(),
        attempts,
        failed,
        provenance,
        bounds: Vec::new(),
    })
}

/// A window's minutes, at least one, and how many attempts ended in each.
pub fn rate(attempts: u64, since: Timestamp, until: Timestamp) -> (f64, f64) {
    let minutes = (duration_ms(since, until).max(60_000) as f64) / 60_000.0;

    (
        minutes,
        ((attempts as f64 / minutes) * 100.0).round() / 100.0,
    )
}

/// Job attempts that ended in a window, counted by name and outcome, with duration percentiles
/// (R24). `counts` holds (name, outcome, attempts) for the whole window; `durations` holds
/// (name, milliseconds) for its newest attempts, of which `sample` are used: one more says that the
/// window has more. Names go through the value
/// patterns, as every job name Spinto shows does.
pub fn throughput(
    range: &str,
    since: Timestamp,
    until: Timestamp,
    counts: &[(String, String, i64)],
    durations: &[(String, i64)],
    sample: usize,
    clipped: bool,
) -> JobThroughput {
    let sampled = durations.len() > sample;
    let durations: Vec<(String, i64)> = durations
        .iter()
        .take(sample)
        .map(|(name, ms)| (redact_text(name), *ms))
        .collect();
    let mut by_outcome: BTreeMap<String, u64> = BTreeMap::new();
    let mut per_name: BTreeMap<String, (u64, BTreeMap<String, u64>)> = BTreeMap::new();
    for (name, outcome, attempts) in counts {
        let attempts = u64::try_from(*attempts).unwrap_or(0);
        *by_outcome.entry(outcome.clone()).or_default() += attempts;
        let (total, outcomes) = per_name.entry(redact_text(name)).or_default();
        *total += attempts;
        *outcomes.entry(outcome.clone()).or_default() += attempts;
    }
    let attempts: u64 = by_outcome.values().sum();
    let (minutes, per_minute) = rate(attempts, since, until);

    let mut jobs: Vec<JobNameThroughput> = per_name
        .into_iter()
        .map(|(name, (attempts, by_outcome))| JobNameThroughput {
            durations: duration_stats(
                durations
                    .iter()
                    .filter(|(sampled, _)| *sampled == name)
                    .map(|(_, ms)| *ms)
                    .collect(),
            ),
            name,
            attempts,
            by_outcome,
        })
        .collect();
    jobs.sort_by(|a, b| {
        b.attempts
            .cmp(&a.attempts)
            .then_with(|| a.name.cmp(&b.name))
    });

    let mut aggregation = vec![
        format!(
            "attempts: job attempts a worker settled between {since} and {until}, as Spinto's JobProcessed listener recorded them, by the outcome the queue reported."
        ),
        format!("perMinute: attempts divided by the window's {minutes:.1} minutes."),
        if sampled {
            format!(
                "durations: nearest-rank percentiles of the newest {sample} attempts' durations, as the queue reported them (including each job's failed hook)."
            )
        } else {
            "durations: nearest-rank percentiles of every counted attempt's duration, as the queue reported it (including each job's failed hook).".to_owned()
        },
        "Not counted: jobs on the sync connection, payloads a worker couldn't decode, and attempts whose worker stopped before settling them.".to_owned(),
    ];
    if clipped {
        aggregation.push(format!(
            "The window starts at {since}, where Spinto's retention starts: older observations were pruned."
        ));
    }

    JobThroughput {
        range: range.to_owned(),
        since,
        until,
        attempts,
        per_minute,
        by_outcome,
        durations: duration_stats(durations.iter().map(|(_, ms)| *ms).collect()),
        jobs,
        aggregation,
        bounds: Vec::new(),
    }
}

fn tree_try(observed: &ObservedTry, later: bool, policy: &PayloadPolicy) -> TreeStepTry {
    let error = match observed.state {
        TryState::Running => Known::NotYet,
        TryState::Succeeded | TryState::Interrupted => Known::None,
        TryState::Retrying | TryState::Failed => {
            error_record(observed.error_line.as_deref(), policy).map_or_else(
                || {
                    Known::unsupported(
                        "Spinto takes a try's error from the runtime's retry warning; a try that failed for good keeps its error on the entry.",
                    )
                },
                Known::value,
            )
        }
    };
    let gone = "The worker stopped before the try ended.";

    TreeStepTry {
        entry_id: observed.entry_id.clone(),
        name: observed.name().to_owned(),
        attempt: observed.number,
        outcome: match observed.state {
            TryState::Running => Known::NotYet,
            TryState::Interrupted => Known::value(AttemptOutcome::Interrupted),
            TryState::Succeeded => Known::value(AttemptOutcome::Succeeded),
            TryState::Retrying if later => Known::value(AttemptOutcome::Failed),
            TryState::Retrying => Known::value(AttemptOutcome::FailedWillRetry),
            TryState::Failed => Known::value(AttemptOutcome::FailedFinal),
        },
        started_at: Known::from_option(
            observed.started_at,
            Known::unknown("Spinto saw this try end but not start."),
        ),
        finished_at: match observed.state {
            TryState::Running => Known::NotYet,
            TryState::Interrupted => Known::unknown(gone),
            _ => Known::from_option(observed.finished_at, Known::None),
        },
        duration_ms: match observed.state {
            TryState::Running => Known::NotYet,
            TryState::Interrupted => Known::unknown(gone),
            _ => Known::from_option(observed.duration_ms, Known::None),
        },
        error,
    }
}

/// One run's observed work, nested: each job attempt, the advance inside it, and the step tries
/// inside that, in the order they started (R32). `gaps` says which counted tries Spinto never saw.
pub fn attempt_tree(
    run_id: &str,
    rows: &[ObservationRow],
    tries: &[ObservedTry],
    gaps: Vec<String>,
    template: Option<&str>,
    policy: &PayloadPolicy,
    provenance: Provenance,
) -> AttemptTree {
    type Key = Option<AttemptOf>;
    let counts = Counts::of(rows);
    let key_of = |job: &Option<String>, attempt: Option<i64>, at: Timestamp| -> Key {
        let (job, attempt) = job.as_deref().zip(attempt)?;
        Some((job.to_owned(), counts.which(job, attempt, at), attempt))
    };
    let mut groups: Vec<(Key, Timestamp)> = Vec::new();
    let mut note =
        |key: Key, at: Timestamp| match groups.iter_mut().find(|(known, _)| *known == key) {
            Some((_, first)) => *first = (*first).min(at),
            None => groups.push((key, at)),
        };
    let advances: Vec<&ObservationRow> = rows
        .iter()
        .filter(|row| row.kind == ADVANCE && row.subject == run_id)
        .collect();
    for advance in &advances {
        let started = minus_ms(advance.at, advance.duration_ms.unwrap_or(0));
        note(
            key_of(&advance.job, advance.job_attempt, advance.at),
            started,
        );
    }
    for observed in tries {
        note(
            key_of(&observed.job, observed.job_attempt, observed.at()),
            observed.at(),
        );
    }
    groups.sort_by_key(|(_, first)| *first);

    let mut by_key = attempts_by_count(rows, &counts, template, policy);
    let job_attempts = groups
        .into_iter()
        .map(|(key, _)| {
            let in_group = |observed: &ObservedTry| {
                key_of(&observed.job, observed.job_attempt, observed.at()) == key
            };
            let group_tries: Vec<TreeStepTry> = tries
                .iter()
                .filter(|observed| in_group(observed))
                .map(|observed| {
                    let later = tries.iter().any(|other| {
                        other.entry_id == observed.entry_id && other.at() > observed.at()
                    });
                    tree_try(observed, later, policy)
                })
                .collect();
            let running = tries
                .iter()
                .any(|observed| in_group(observed) && observed.state == TryState::Running);
            let group_advances: Vec<&&ObservationRow> = advances
                .iter()
                .filter(|advance| key_of(&advance.job, advance.job_attempt, advance.at) == key)
                .collect();

            let advances = if group_advances.is_empty() {
                let (outcome, ended): (Known<String>, Known<Timestamp>) = if running {
                    (Known::NotYet, Known::NotYet)
                } else {
                    let gone = "The advance didn't end: its worker stopped first.";
                    (Known::unknown(gone), Known::unknown(gone))
                };
                vec![TreeAdvance {
                    workflow: tries
                        .iter()
                        .find(|observed| in_group(observed))
                        .map(|observed| observed.workflow.clone())
                        .unwrap_or_default(),
                    outcome,
                    started_at: Known::unknown(
                        "Spinto records an advance when it ends, with how long it took.",
                    ),
                    finished_at: ended.clone(),
                    duration_ms: match ended {
                        Known::NotYet => Known::NotYet,
                        _ => Known::unknown("The advance didn't end: its worker stopped first."),
                    },
                    tries: group_tries,
                }]
            } else {
                let last = group_advances.len() - 1;
                let mut remaining = Some(group_tries);
                group_advances
                    .iter()
                    .enumerate()
                    .map(|(index, advance)| TreeAdvance {
                        workflow: advance.name.clone(),
                        outcome: Known::from_option(advance.outcome.clone(), Known::None),
                        started_at: advance.duration_ms.map_or_else(
                            || Known::unknown("The advance's duration wasn't recorded."),
                            |ms| Known::value(minus_ms(advance.at, ms)),
                        ),
                        finished_at: Known::value(advance.at),
                        duration_ms: Known::from_option(advance.duration_ms, Known::None),
                        // One advance runs per job attempt, so its tries all belong to it.
                        tries: if index == last {
                            remaining.take().unwrap_or_default()
                        } else {
                            Vec::new()
                        },
                    })
                    .collect()
            };

            TreeJobAttempt {
                attempt: match &key {
                    Some(key) => by_key
                        .remove(key)
                        .map_or_else(|| Known::unknown(NO_OUTCOME), Known::value),
                    None => Known::unsupported("These step tries ran outside a queued job."),
                },
                advances,
            }
        })
        .collect();

    AttemptTree {
        run_id: run_id.to_owned(),
        job_attempts,
        links: links(rows)
            .into_iter()
            .filter(|link| link.run_id == run_id)
            .collect(),
        gaps,
        provenance,
    }
}

/// Why a counted try has no observation.
const UNOBSERVED_TRY: &str = "the runtime keeps only the latest failed try's error, and Spinto didn't observe this try: it ran before Spinto was installed or outside its retention window, the observer missed it, or it is older than the observations this read reached";

/// The column observed times come from.
const OBSERVED_AT: &str = "spinto_observations.at";

fn interrupted_attempt(observed: &ObservedTry) -> Attempt {
    Attempt {
        number: observed.number,
        outcome: AttemptOutcome::Interrupted,
        error: Known::None,
        started_at: observed.started_at,
        finished_at: Known::unknown("the worker stopped before the try ended"),
        retry_at: Known::None,
        source: Source::Observation,
    }
}

/// An entry's tries: the store's, with what Spinto observed filled in. A counted try that Spinto
/// observed carries `source: observation`; the last try keeps the store's outcome and error. Tries
/// a stopped worker cut short go before the counted try that repeated them. A counted try Spinto
/// didn't observe stays unrecorded and says why (R14, R19).
pub fn merge_attempts(
    attempts: &[Attempt],
    current: &[&ObservedTry],
    policy: &PayloadPolicy,
) -> Vec<Attempt> {
    let counted = |number: u32| {
        current
            .iter()
            .filter(|observed| observed.counted() && observed.number == number)
            .max_by_key(|observed| observed.at())
    };
    let interrupted = |number: u32| {
        current
            .iter()
            .filter(move |observed| {
                observed.state == TryState::Interrupted && observed.number == number
            })
            .map(|observed| interrupted_attempt(observed))
    };
    let mut merged = Vec::new();
    for attempt in attempts {
        merged.extend(interrupted(attempt.number));
        merged.push(match counted(attempt.number) {
            Some(observed) if attempt.source == Source::Derived => Attempt {
                number: attempt.number,
                outcome: AttemptOutcome::Failed,
                error: error_record(observed.error_line.as_deref(), policy).map_or_else(
                    || {
                        Known::unknown(
                            "Spinto saw the try fail, but the runtime logged no error for it",
                        )
                    },
                    Known::value,
                ),
                started_at: observed.started_at,
                finished_at: Known::from_option(observed.finished_at, Known::None),
                retry_at: Known::unsupported(
                    "Spinto observes when a try ends, not when the runtime scheduled the next one",
                ),
                source: Source::Observation,
            },
            Some(observed) => Attempt {
                started_at: observed.started_at,
                finished_at: match &attempt.finished_at {
                    Known::Value { .. } => attempt.finished_at.clone(),
                    _ => Known::from_option(observed.finished_at, attempt.finished_at.clone()),
                },
                source: Source::Observation,
                ..attempt.clone()
            },
            None if attempt.source == Source::Derived => Attempt {
                error: Known::unsupported(UNOBSERVED_TRY),
                ..attempt.clone()
            },
            None => attempt.clone(),
        });
    }
    let last = attempts
        .iter()
        .map(|attempt| attempt.number)
        .max()
        .unwrap_or(0);
    let mut later: Vec<&&ObservedTry> = current
        .iter()
        .filter(|observed| observed.state == TryState::Interrupted && observed.number > last)
        .collect();
    later.sort_by_key(|observed| (observed.number, observed.at()));
    merged.extend(
        later
            .into_iter()
            .map(|observed| interrupted_attempt(observed)),
    );

    merged
}

fn event(
    at: Timestamp,
    kind: TimelineKind,
    entry_id: Option<String>,
    label: String,
    detail: Option<String>,
    source: Source,
    field: String,
) -> TimelineEvent {
    TimelineEvent {
        seq: 0,
        at,
        kind,
        entry_id,
        label,
        detail,
        source,
        field,
        earlier: None,
    }
}

fn in_job(observed: &ObservedTry) -> String {
    match (&observed.job, observed.job_attempt) {
        (Some(job), Some(attempt)) => format!(" in job {job}, attempt {attempt}"),
        _ => String::new(),
    }
}

/// The timeline events of observed tries, advances and run endings, and a gap for each entry with
/// counted tries Spinto didn't observe (R18, R19). Tries the store already shows, the last of a
/// finished entry, aren't repeated.
fn observed_events(
    detail: &RunDetail,
    rows: &[ObservationRow],
    tries: &[ObservedTry],
    policy: &PayloadPolicy,
) -> Vec<TimelineEvent> {
    let run_id = detail.run.id.as_str();
    let mut events = Vec::new();

    let shown_by_store = |observed: &ObservedTry| {
        detail.entries.iter().any(|entry| {
            entry.id == observed.entry_id
                && matches!(entry.status, EntryStatus::Completed | EntryStatus::Failed)
                && observed.counted()
                && observed.number == entry.tries
                && current_tries(tries, &entry.id, entry.started_at)
                    .iter()
                    .any(|current| std::ptr::eq(*current, observed))
        })
    };
    for observed in tries.iter().filter(|observed| !shown_by_store(observed)) {
        let name = observed.name();
        let number = observed.number;
        let took = observed
            .duration_ms
            .map(|ms| format!(" It took {ms} ms."))
            .unwrap_or_default();
        let entry_id = Some(observed.entry_id.clone());
        let started = (
            TimelineKind::TryStarted,
            format!("Started {name} (try {number})"),
            format!("Started{}. The try hasn't ended.", in_job(observed)),
        );
        let mut earlier = None;
        let (at, kind, label, text) = match observed.state {
            TryState::Running => (observed.at(), started.0, started.1, started.2),
            TryState::Interrupted => {
                // Until an observation showed the job attempt had ended, the try was only started.
                earlier = Some(EarlierEvent {
                    until: observed
                        .ended_seen_at
                        .unwrap_or(detail.run.provenance.read_at),
                    kind: started.0,
                    label: started.1,
                    detail: Some(started.2),
                });
                (
                    observed.at(),
                    TimelineKind::TryInterrupted,
                    format!("{name} (try {number}) was cut short"),
                    format!(
                        "Started{}, and its worker stopped before the try ended. The runtime doesn't count this try.",
                        in_job(observed)
                    ),
                )
            }
            TryState::Succeeded => (
                observed.finished_at.unwrap_or(observed.at()),
                TimelineKind::TrySucceeded,
                format!("{name} (try {number}) succeeded"),
                format!("Ran{}.{took}", in_job(observed)),
            ),
            TryState::Retrying | TryState::Failed => {
                let error = error_record(observed.error_line.as_deref(), policy)
                    .map(|error| format!(" {}", error.first_line))
                    .unwrap_or_default();
                (
                    observed.finished_at.unwrap_or(observed.at()),
                    TimelineKind::TryFailed,
                    format!("{name} (try {number}) failed"),
                    format!("Ran{}.{took}{error}", in_job(observed)),
                )
            }
        };
        events.push(TimelineEvent {
            earlier,
            ..event(
                at,
                kind,
                entry_id,
                label,
                Some(text),
                Source::Observation,
                OBSERVED_AT.into(),
            )
        });
    }

    for row in rows
        .iter()
        .filter(|row| row.subject == run_id && row.kind == ADVANCE)
    {
        let job = match (&row.job, row.job_attempt) {
            (Some(job), Some(attempt)) => format!("Job {job}, attempt {attempt}"),
            _ => "A worker".to_owned(),
        };
        let outcome = row.outcome.as_deref().unwrap_or("ended");
        let took = row
            .duration_ms
            .map(|ms| format!(" after {}", duration_words(ms)))
            .unwrap_or_default();
        events.push(event(
            row.at,
            TimelineKind::Advanced,
            None,
            format!("{job} advanced the run"),
            Some(format!("The advance {outcome}{took}.")),
            Source::Observation,
            OBSERVED_AT.into(),
        ));
    }

    let mut endings: Vec<&ObservationRow> = rows
        .iter()
        .filter(|row| row.subject == run_id && row.kind == RUN_ENDED)
        .collect();
    endings.sort_by_key(|row| row.at);
    let store_ending = match detail.run.status {
        crate::contracts::RunStatus::Completed => Some("completed"),
        crate::contracts::RunStatus::Failed => Some("failed"),
        crate::contracts::RunStatus::Cancelled => Some("cancelled"),
        _ => None,
    };
    if let Some(last) = endings.last()
        && store_ending.is_some()
        && last.outcome.as_deref() == store_ending
    {
        endings.pop();
    }
    for row in endings {
        let (kind, label) = match row.outcome.as_deref() {
            Some("completed") => (TimelineKind::RunCompleted, "Run completed"),
            Some("failed") => (TimelineKind::RunFailed, "Run failed"),
            _ => (TimelineKind::RunCancelled, "Run cancelled"),
        };
        let detail = row
            .error_line
            .as_deref()
            .map(|line| policy.error(line).first_line);
        events.push(event(
            row.at,
            kind,
            None,
            label.into(),
            detail,
            Source::Observation,
            OBSERVED_AT.into(),
        ));
    }

    for entry in detail
        .entries
        .iter()
        .filter(|entry| entry.kind == EntryKind::Step)
    {
        let missing: Vec<String> = entry
            .attempts
            .iter()
            .filter(|attempt| {
                attempt.source == Source::Derived && attempt.outcome == AttemptOutcome::Failed
            })
            .map(|attempt| attempt.number.to_string())
            .collect();
        if missing.is_empty() {
            continue;
        }
        let tries = if missing.len() == 1 {
            format!("Try {}", missing[0])
        } else {
            format!("Tries {}", missing.join(", "))
        };
        let table = entry.provenance.table.as_deref().unwrap_or("entry");
        events.push(event(
            entry.started_at,
            TimelineKind::Gap,
            Some(entry.id.clone()),
            format!("{tries} of {} weren't observed", entry.name),
            Some("The runtime counted them, but Spinto has no record of when they ran or how they failed: they ran before Spinto was installed or outside its retention window, the observer missed them, or they are older than the observations this read reached.".into()),
            Source::Derived,
            format!("{table}.tries"),
        ));
    }

    events
}

fn counted(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

/// What the observer saw of a run, merged into its detail: the entries' tries, the timeline, and
/// where an unfinished run stands. Returns the evidence check that says what was merged.
pub fn observe(
    detail: &mut RunDetail,
    rows: &[ObservationRow],
    retention_days: u64,
    policy: &PayloadPolicy,
) -> EvidenceCheck {
    let run_id = detail.run.id.clone();
    let lease_lapsed = detail.run.activity == Activity::LeaseLapsed;
    let tries = tries(&run_id, rows, lease_lapsed);

    for entry in detail
        .entries
        .iter_mut()
        .filter(|entry| entry.kind == EntryKind::Step)
    {
        let current = current_tries(&tries, &entry.id, entry.started_at);
        entry.attempts = merge_attempts(&entry.attempts, &current, policy);
    }

    let mut timeline = std::mem::take(&mut detail.timeline);
    timeline.extend(observed_events(detail, rows, &tries, policy));
    timeline.sort_by_key(|event| event.at);
    for (seq, event) in timeline.iter_mut().enumerate() {
        event.seq = u32::try_from(seq).unwrap_or(u32::MAX);
    }
    detail.timeline = timeline;

    // Only a running run is at a step that has no row yet: a try that is running now, or, once the
    // lease lapsed, the try its stopped worker left behind.
    let at_step = tries
        .iter()
        .rev()
        .find(|observed| match detail.run.activity {
            Activity::Running => observed.state == TryState::Running,
            Activity::LeaseLapsed => observed.state == TryState::Interrupted,
            _ => false,
        });
    if let Some(observed) = at_step {
        let started = observed
            .started_at
            .map(|at| format!(" at {at}"))
            .unwrap_or_default();
        let label = match observed.state {
            TryState::Running => format!(
                "A worker is running {} (try {}), which Spinto observed start{started}. The store records the try when it ends.",
                observed.name(),
                observed.number
            ),
            _ => format!(
                "Spinto observed {} (try {}) start{started}, and its worker stopped before it ended. When another worker takes the run over, the try starts again from the beginning.",
                observed.name(),
                observed.number
            ),
        };
        detail.graph.frontier.label.clone_from(&label);
        for node in detail
            .graph
            .nodes
            .iter_mut()
            .filter(|node| node.id == "run:frontier")
        {
            node.label.clone_from(&label);
        }
    }

    let of_run = |kind: &str| {
        rows.iter()
            .filter(|row| row.subject == run_id && row.kind == kind)
            .count()
    };
    let (tried, advances, endings) = (of_run(STEP_TRY), of_run(ADVANCE), of_run(RUN_ENDED));
    let cut_short = tries
        .iter()
        .filter(|observed| observed.state == TryState::Interrupted)
        .count();
    let seen = tried + advances + endings + cut_short > 0;
    let unread = detail
        .facts
        .evidence
        .bounds
        .iter()
        .any(|bound| bound.id.ends_with("bservations") && bound.reason.is_some());
    let (outcome, text) = if !seen {
        (
            CheckOutcome::NotRun,
            format!(
                "Spinto has no observations of this run: it ran before Spinto was installed, more than {retention_days} days ago, or in processes without Spinto's observer. Tries the runtime counted are shown without their times and errors."
            ),
        )
    } else {
        (
            if unread {
                CheckOutcome::Blocked
            } else {
                CheckOutcome::Pass
            },
            format!(
                "Spinto observed {}, {} cut short by a stopped worker, {} and {}, and merged them into the tries and the timeline. Observations are kept for {retention_days} days.{}",
                counted(tried, "step try", "step tries"),
                counted(cut_short, "try", "tries"),
                counted(advances, "advance", "advances"),
                counted(endings, "run ending", "run endings"),
                if unread {
                    " The run has more than Spinto reads, so these are its newest."
                } else {
                    ""
                },
            ),
        )
    };
    let fact = &mut detail.facts.observation;
    fact.availability = if rows.iter().any(|row| row.subject == run_id) {
        ObservationAvailability::Available
    } else {
        ObservationAvailability::None
    };
    if unread {
        fact.completeness = Completeness::Partial;
    }
    fact.detail = if seen && unread {
        "Spinto has more observations of the run than it reads, so the oldest are missing here. Its observers don't record yet what they covered, so others may be missing too.".into()
    } else if seen {
        "Spinto observed parts of the run. Its observers don't record yet what they covered, so it can't tell whether something is missing.".into()
    } else {
        text.clone()
    };

    EvidenceCheck {
        id: "observations".into(),
        label: "Spinto's observations".into(),
        outcome,
        detail: text,
        source: Source::Observation,
    }
}

/// A duration as the dashboard writes it, so a sentence the server words reads like the
/// figures beside it (`formatDuration` in resources/js/components/ui/format.ts): `17ms`,
/// `20.0s`, `1m 05s`, `2h 03m`, `1d 4h`.
fn duration_words(ms: i64) -> String {
    let ms = ms.max(0);
    let seconds = ms / 1000;
    let minutes = ms / 60_000;
    let hours = ms / 3_600_000;

    if ms < 1000 {
        format!("{ms}ms")
    } else if ms < 60_000 {
        format!("{}.{}s", ms / 1000, ms % 1000 / 100)
    } else if seconds < 3600 {
        format!("{}m {:02}s", seconds / 60, seconds % 60)
    } else if minutes < 1440 {
        format!("{}h {:02}m", minutes / 60, minutes % 60)
    } else {
        format!("{}d {}h", hours / 24, hours % 24)
    }
}

#[cfg(test)]
mod duration_words_tests {
    use super::duration_words;

    #[test]
    fn durations_read_as_the_dashboard_writes_them() {
        assert_eq!(duration_words(17), "17ms");
        assert_eq!(duration_words(20_012), "20.0s");
        assert_eq!(duration_words(9_999), "9.9s");
        assert_eq!(duration_words(65_000), "1m 05s");
        assert_eq!(duration_words(7_380_000), "2h 03m");
        assert_eq!(duration_words(100_800_000), "1d 4h");
        assert_eq!(duration_words(-5), "0ms");
    }
}
