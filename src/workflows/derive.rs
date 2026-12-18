//! Pure functions from stored rows to `spinto.v1` records: activity, attempts, the timeline and
//! the observed execution graph. No I/O here, so every rule is unit-tested against real row
//! shapes.
//!
//! The rules follow what the runtime writes (`laravel-rust` 0.1.4, unchanged in 0.4.0):
//!
//! - A step's row appears when its first try ends. While a try runs, the store has no trace of it.
//! - A failed try that will be retried leaves the step `pending`, with `tries`, the try's `error`
//!   and the retry time in `wake_at`. A later success clears the error.
//! - Sleeps and waits get their row when the run reaches them, `pending` until they end. A wait's
//!   `wake_at` is its timeout, and a wait that completed without an output timed out.
//! - `started_at` is when the run first reached the entry, so a step's duration includes the
//!   backoff between its tries.

use std::collections::BTreeMap;

use laravel::time::Timestamp;

use super::facts;
use super::redaction::{Names, PayloadPolicy};
use super::rows::{JournalCut, ResumeRow, RunPayloads, RunRecord, RunRow, Scope, StepRow, WaitRow};
use crate::contracts::{
    Activity, Attempt, AttemptOutcome, CheckOutcome, EarlierEvent, Entry, EntryKind, EntryRef,
    EntryStatus, ErrorRecord, EvidenceCheck, ExecutionGraph, Frontier, FrontierKind, GraphEdge,
    GraphEdgeKind, GraphNode, GraphNodeKind, Known, Payload, Provenance, RunDetail, RunStatus,
    RunSummary, Source, TimelineEvent, TimelineKind, WaitCondition, WaitEnd, WaitState,
};

/// What the timeline says of an entry the run left pending when it ended.
const ABANDONED: &str = "Abandoned: the run ended while this entry was pending, so its scheduled time no longer applies.";

/// The graph node that stands for the entries of a cut journal that weren't read.
const UNREAD: &str = "run:unread";

/// Why a purged run's data is gone.
pub const PURGED: &str =
    "the run was started with `purge_when_finished`, so the store deleted this when it finished";

/// Why earlier tries have no times.
const TRY_TIMES: &str =
    "the runtime records when a step was first reached and when it finished, not when each try ran";

/// Why a pending step's last try has no end time.
const PENDING_TRY_END: &str =
    "the runtime doesn't record when a failed try ended; `wake_at` is when it tries again";

/// Why Spinto doesn't know whether a token's value arrived.
const TOKEN_UNREAD: &str =
    "Spinto didn't read all of the run's tokens, so the value may have arrived";

/// The stable ID of an entry within its run: `kind:name`.
pub fn entry_id(kind: &str, name: &str) -> String {
    format!("{kind}:{name}")
}

/// The token of an inbox entry, whose name is `token #N`.
pub fn inbox_token(name: &str) -> &str {
    name.rsplit_once(" #").map_or(name, |(token, _)| token)
}

/// One run's entry names and wait tokens as Spinto shows them, replaced in place in the order the
/// run reached them. This is the one place names leave the store's rows, so every record built from
/// the rows, and every page and tool built from the records, shows the same replacement. An inbox
/// entry keeps its value number, so `token #2` becomes `[redacted 1] #2`.
pub fn show_names(
    names: &mut Names,
    steps: &mut [StepRow],
    waits: &mut [WaitRow],
    resumes: &mut [ResumeRow],
) {
    for step in steps {
        step.name = match step.name.rsplit_once(" #") {
            Some((token, number)) if step.kind == "inbox" => {
                format!("{} #{number}", names.show(token))
            }
            _ => names.show(&step.name),
        };
    }
    for wait in waits {
        wait.token = names.show(&wait.token);
    }
    for resume in resumes {
        resume.token = names.show(&resume.token);
    }
}

/// Which stored names the record shows replaced, and why (R2). `None` when it shows them all.
pub fn names_check(record: &RunRecord, scope: &Scope) -> Option<EvidenceCheck> {
    let tables = &scope.tables;
    let entries: Vec<String> = record
        .steps
        .iter()
        .filter(|step| Names::is_replaced(&step.name))
        .map(|step| format!("`{}`", entry_id(&step.kind, &step.name)))
        .collect();
    let mut paths = Vec::new();
    if !entries.is_empty() {
        paths.push(format!(
            "{} of {}",
            field(scope, &tables.steps, "name"),
            entries.join(", ")
        ));
    }
    let waits = record.waits.iter().flatten().map(|row| &row.token);
    let resumes = record.resumes.iter().flatten().map(|row| &row.token);
    // The record keeps attribute names as stored; the summary replaces them.
    let attributes = record.attributes.keys();
    for (column, rows) in [
        (
            format!("{}.token", tables.waits),
            waits.filter(|token| Names::is_replaced(token)).count(),
        ),
        (
            format!("{}.token", tables.resumes),
            resumes.filter(|token| Names::is_replaced(token)).count(),
        ),
        (
            format!("{}.name", tables.attributes),
            attributes.filter(|name| Names::replaces(name)).count(),
        ),
    ] {
        if rows > 0 {
            let rows = if rows == 1 {
                "1 row".to_owned()
            } else {
                format!("{rows} rows")
            };
            paths.push(format!("{column} of {rows}"));
        }
    }
    if paths.is_empty() {
        return None;
    }

    Some(EvidenceCheck {
        id: "redacted-names".into(),
        label: "Redacted names".into(),
        outcome: CheckOutcome::Pass,
        detail: format!(
            "Spinto replaced names that look like credentials, so they never leave the server: {}. Each distinct name is shown as `[redacted N]`, numbered in the order the run reached it, so its entries stay apart; attribute names are numbered on their own, in name order, and their values are hidden. Spinto shows no part of the name and no hash of it.",
            paths.join("; ")
        ),
        source: Source::Derived,
    })
}

/// The value number an entry reads: 1 for a wait, `N` for an inbox entry named `token #N`.
pub fn value_number(kind: &str, name: &str) -> Option<i64> {
    match kind {
        "wait" => Some(1),
        "inbox" => name
            .rsplit_once(" #")
            .and_then(|(_, number)| number.parse().ok()),
        _ => None,
    }
}

/// The value that arrived for a wait or inbox entry and that no worker has read yet.
pub fn value_for<'a>(step: &StepRow, resumes: &'a [ResumeRow]) -> Option<&'a ResumeRow> {
    let token = match step.kind.as_str() {
        "inbox" => inbox_token(&step.name),
        _ => step.name.as_str(),
    };
    let number = value_number(&step.kind, &step.name)?;

    resumes
        .iter()
        .find(|row| row.token == token && row.number == number)
}

/// Whether the store deleted the run's data: purged runs that have ended.
pub fn is_purged(run: &RunRow) -> bool {
    run.purge_data && RunStatus::from_raw(&run.status).has_ended()
}

/// Milliseconds from `from` to `to`, rounded towards zero.
pub fn duration_ms(from: Timestamp, to: Timestamp) -> i64 {
    (to.as_microsecond() - from.as_microsecond()) / 1000
}

fn tries(step: &StepRow) -> u32 {
    u32::try_from(step.tries.max(0)).unwrap_or(u32::MAX)
}

fn is_pending(step: &StepRow) -> bool {
    step.status == "pending"
}

fn is_wait(step: &StepRow) -> bool {
    matches!(step.kind.as_str(), "wait" | "inbox")
}

/// The entry the run reached last: the latest `started_at`, then the latest in journal order.
fn last_reached(steps: &[StepRow]) -> Option<usize> {
    steps
        .iter()
        .enumerate()
        .max_by_key(|(index, step)| (step.started_at, *index))
        .map(|(index, _)| index)
}

/// The entry a run is at, as an index into `steps` (which must be in journal order). `None` when a
/// cut journal can't say: the entry may be one that wasn't read.
///
/// An unfinished run is at its pending entry: the one whose `wake_at` is the run's `wake_at`, or
/// else its first pending wait, or else its last pending entry. A failed run is at the entry that
/// failed last, since the run may have caught an earlier failure. Otherwise the run is at the entry
/// it reached last.
pub fn current_entry(run: &RunRow, steps: &[StepRow]) -> Option<usize> {
    let status = RunStatus::from_raw(&run.status);
    let pending: Vec<usize> = (0..steps.len())
        .filter(|&index| is_pending(&steps[index]))
        .collect();

    if !status.has_ended() {
        let woken = run.wake_at.and_then(|wake_at| {
            pending
                .iter()
                .copied()
                .find(|&index| steps[index].wake_at == Some(wake_at))
        });
        // Any pending entry that wasn't read could be the one, unless the run's own wake-up names it.
        if run.cut.as_ref().is_some_and(|cut| cut.pending_unread) {
            return woken;
        }
        let waiting = || {
            pending
                .iter()
                .copied()
                .find(|&index| is_wait(&steps[index]))
        };
        if let Some(index) = woken.or_else(waiting).or_else(|| pending.last().copied()) {
            return Some(index);
        }
    } else if status == RunStatus::Failed
        && let Some(index) = (0..steps.len())
            .filter(|&index| steps[index].status == "failed")
            .max_by_key(|&index| (steps[index].finished_at, index))
    {
        // Unless an entry that wasn't read ended later, and may be the one.
        return Some(index).filter(|&index| {
            run.cut
                .as_ref()
                .is_none_or(|cut| cut.last_finished_at <= steps[index].finished_at)
        });
    } else if status == RunStatus::Failed && run.cut.is_some() {
        return None;
    }

    last_reached(steps).filter(|&index| {
        run.cut
            .as_ref()
            .is_none_or(|cut| cut.last_started_at <= Some(steps[index].started_at))
    })
}

/// Why a cut journal doesn't say which entry the run is at.
fn unread_entry(cut: &JournalCut) -> String {
    if cut.read == 0 {
        format!(
            "this list didn't read the run's journal, which has {} entries; the run's page reads its newest",
            cut.entries
        )
    } else {
        format!(
            "Spinto read the newest {} of the run's {} entries, and it may be one of the others",
            cut.read, cut.entries
        )
    }
}

/// What a run is doing at `now`. `waiting` in the runtime covers sleeping, waiting for a resume
/// and waiting to retry a step; the run's pending entry tells them apart. Three states come from
/// the clock and the waits table instead:
///
/// - A waiting run that holds a resumed value no worker has read is waiting for a worker, not for
///   a person. When the waits table couldn't say, a run with a pending wait is `Unknown`.
/// - A waiting run whose `wake_at` passed is overdue: its wake-up job is late or lost. Spinto
///   can't tell which from the workflow tables.
/// - A running run whose `leased_until` passed has lost its worker, which stopped or stalled.
pub fn activity(run: &RunRow, steps: &[StepRow], now: Timestamp) -> Activity {
    match RunStatus::from_raw(&run.status) {
        RunStatus::Pending => Activity::Queued,
        RunStatus::Running if run.leased_until.is_some_and(|until| until <= now) => {
            Activity::LeaseLapsed
        }
        RunStatus::Running => Activity::Running,
        RunStatus::Completed | RunStatus::Failed | RunStatus::Cancelled => Activity::Finished,
        RunStatus::Unrecognized => Activity::Unknown,
        RunStatus::Waiting if run.resumed == Some(true) => Activity::AwaitingWorker,
        RunStatus::Waiting if may_be_resumed(run, steps) => Activity::Unknown,
        RunStatus::Waiting if run.wake_at.is_some_and(|wake_at| wake_at <= now) => {
            Activity::Overdue
        }
        RunStatus::Waiting => {
            let pending = current_entry(run, steps)
                .map(|index| &steps[index])
                .filter(|step| is_pending(step));
            match pending {
                Some(step) if step.kind == "sleep" => Activity::Sleeping,
                Some(step) if is_wait(step) => Activity::AwaitingResume,
                Some(step) if step.kind == "step" && step.tries > 0 && step.wake_at.is_some() => {
                    Activity::RetryScheduled
                }
                _ => Activity::Unknown,
            }
        }
    }
}

/// Whether the value an unfinished run waits for may have arrived without Spinto knowing.
fn may_be_resumed(run: &RunRow, steps: &[StepRow]) -> bool {
    run.resumed.is_none()
        && (steps.iter().any(|step| is_pending(step) && is_wait(step))
            || run.cut.as_ref().is_some_and(|cut| cut.pending_unread))
}

/// An entry's place in the whole journal, from its place among the ones that were read, which are
/// the newest.
fn place(run: &RunRow, index: usize) -> u32 {
    let unread = run.cut.as_ref().map_or(0, JournalCut::unread);

    u32::try_from(unread + index as u64).unwrap_or(u32::MAX)
}

/// A pointer to the entry at `index`.
pub fn entry_ref(run: &RunRow, steps: &[StepRow], index: usize) -> EntryRef {
    let step = &steps[index];

    EntryRef {
        id: entry_id(&step.kind, &step.name),
        index: place(run, index),
        kind: EntryKind::from_raw(&step.kind),
        name: step.name.clone(),
        status: entry_status(run, step),
    }
}

/// An entry's status. A pending entry of a run that has ended is abandoned: nothing will move it
/// on, and its scheduled time no longer applies.
pub fn entry_status(run: &RunRow, step: &StepRow) -> EntryStatus {
    match EntryStatus::from_raw(&step.status) {
        EntryStatus::Pending if RunStatus::from_raw(&run.status).has_ended() => {
            EntryStatus::Abandoned
        }
        status => status,
    }
}

/// The latest time in the run or its entries, the ones a limit left out too: created, reached,
/// finished. Scheduled times aren't activity, so `wake_at` doesn't count.
pub fn last_activity_at(run: &RunRow, steps: &[StepRow]) -> Timestamp {
    steps
        .iter()
        .flat_map(|step| [Some(step.started_at), step.finished_at])
        .chain([Some(run.created_at), run.finished_at])
        .chain(
            run.cut
                .iter()
                .flat_map(|cut| [cut.last_started_at, cut.last_finished_at]),
        )
        .flatten()
        .max()
        .unwrap_or(run.created_at)
}

/// The tokens a run that hasn't ended waits for now, as `RunInfo::waiting_for` lists them.
pub fn waiting_for(steps: &[StepRow]) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    for step in steps.iter().filter(|step| is_pending(step)) {
        let token = match step.kind.as_str() {
            "wait" => step.name.as_str(),
            "inbox" => inbox_token(&step.name),
            _ => continue,
        };
        if !tokens.iter().any(|known| known == token) {
            tokens.push(token.to_owned());
        }
    }

    tokens
}

/// Whether a wait or inbox entry timed out: `Some(true)` when it did, `Some(false)` when it was
/// resumed or isn't a finished wait, `None` when the store no longer says.
///
/// A completed wait without an output timed out. A purged run's entries lost their outputs, so
/// then only the times can tell: a wait that ended before its timeout, or that had none, was
/// resumed.
pub fn timed_out(step: &StepRow, purged: bool) -> Option<bool> {
    if let Some(timed_out) = step.timed_out {
        return Some(timed_out);
    }
    if !is_wait(step) || step.status != "completed" {
        return Some(false);
    }
    if purged || !step.output_read {
        return match (step.wake_at, step.finished_at) {
            (None, _) => Some(false),
            (Some(timeout), Some(finished)) if finished < timeout => Some(false),
            _ => None,
        };
    }

    Some(step.output.is_none())
}

/// [`timed_out`], for the entry's record.
fn ended_by(step: &StepRow, status: EntryStatus, purged: bool) -> Known<WaitEnd> {
    match (is_wait(step), status) {
        (true, EntryStatus::Pending) => Known::NotYet,
        (true, EntryStatus::Completed) => match timed_out(step, purged) {
            Some(true) => Known::value(WaitEnd::TimedOut),
            Some(false) => Known::value(WaitEnd::Resumed),
            None => Known::unavailable(PURGED),
        },
        _ => Known::None,
    }
}

fn provenance(scope: &Scope, table: Option<&str>, key: String) -> Provenance {
    let table = match scope.source {
        Source::WorkflowStore => table.map(str::to_owned),
        _ => None,
    };

    Provenance {
        source: scope.source,
        store: scope.store.clone(),
        connection: scope.connection.clone(),
        table,
        key: Some(key),
        read_at: scope.read_at,
    }
}

fn entry_key(run: &RunRow, step: &StepRow) -> String {
    format!("run_id={}, kind={}, name={}", run.id, step.kind, step.name)
}

/// The column a time came from, such as `workflow_steps.finished_at`, or the runtime API field
/// when the record came from `laravel::workflow::find`.
fn field(scope: &Scope, table: &str, column: &str) -> String {
    match scope.source {
        Source::RuntimeApi => {
            let record = if table == scope.tables.runs {
                "RunInfo"
            } else {
                "StepInfo"
            };
            format!("{record}::{column}")
        }
        _ => format!("{table}.{column}"),
    }
}

/// The run's failure: a failed run's error, or a cancelled run's reason.
fn failure(run: &RunRow, policy: &PayloadPolicy) -> Known<ErrorRecord> {
    match RunStatus::from_raw(&run.status) {
        RunStatus::Failed | RunStatus::Cancelled => match &run.error {
            Some(error) => Known::value(policy.error(error)),
            None if is_purged(run) && run.status == "failed" => Known::unavailable(PURGED),
            None => Known::None,
        },
        RunStatus::Completed => Known::None,
        RunStatus::Unrecognized => Known::unknown(format!(
            "the run's status `{}` isn't one Spinto knows",
            run.status
        )),
        _ => Known::NotYet,
    }
}

/// Nothing yet for an unfinished run, nothing at all for one that ended.
fn absent<T>(ended: bool) -> Known<T> {
    if ended { Known::None } else { Known::NotYet }
}

/// Nothing reached, unless a cut journal can't say so.
fn unreached<T>(run: &RunRow, ended: bool) -> Known<T> {
    match &run.cut {
        Some(cut) => Known::unknown(unread_entry(cut)),
        None => absent(ended),
    }
}

/// One row of the runs explorer.
pub fn summary(
    run: &RunRow,
    steps: &[StepRow],
    attributes: &BTreeMap<String, String>,
    scope: &Scope,
    policy: &PayloadPolicy,
) -> RunSummary {
    let status = RunStatus::from_raw(&run.status);
    let ended = status.has_ended();
    let current = current_entry(run, steps);
    let (duration_ms, duration_is_final) = match run.finished_at {
        Some(finished_at) if ended => (duration_ms(run.created_at, finished_at), true),
        _ => (duration_ms(run.created_at, scope.read_at).max(0), false),
    };
    let tries = match current {
        Some(index) if steps[index].kind == "step" => Known::value(self::tries(&steps[index])),
        Some(_) => Known::None,
        None => unreached(run, ended),
    };

    RunSummary {
        id: run.id.clone(),
        workflow: run.workflow.clone(),
        status,
        status_raw: run.status.clone(),
        activity: activity(run, steps, scope.read_at),
        queue: format!("{}:{}", run.connection, run.queue),
        created_at: run.created_at,
        finished_at: match run.finished_at {
            Some(finished_at) => Known::value(finished_at),
            None if ended => {
                Known::unknown("the run ended, but the store has no finish time for it")
            }
            None => Known::NotYet,
        },
        wake_at: Known::from_option(run.wake_at, Known::None),
        last_activity_at: last_activity_at(run, steps),
        duration_ms,
        duration_is_final,
        current_entry: current.map_or_else(
            || unreached(run, ended),
            |index| Known::value(entry_ref(run, steps, index)),
        ),
        tries,
        failure: failure(run, policy),
        attributes: policy.attributes(attributes),
        // A run that has ended waits for nothing, whatever its last entry still says.
        waiting_for: if ended {
            Vec::new()
        } else {
            waiting_for(steps)
        },
        purged: is_purged(run),
        provenance: provenance(scope, Some(&scope.tables.runs), format!("id={}", run.id)),
    }
}

/// The tries of a step, from what the runtime keeps: the try count and the last failed try's error.
///
/// Tries `1..n-1` failed, or there would have been no try `n`. Their errors and times are gone.
/// The last try's outcome comes from the entry's status. A try that a crashed worker never
/// reported isn't counted by the runtime, so it isn't here either.
pub fn attempts(
    step: &StepRow,
    status: EntryStatus,
    error: &Known<ErrorRecord>,
    source: Source,
) -> Vec<Attempt> {
    let count = tries(step);
    if step.kind != "step" || count == 0 || status == EntryStatus::Unrecognized {
        return Vec::new();
    }
    let lost_error = if status == EntryStatus::Completed {
        "the runtime keeps only the latest failed try's error, and clears it when a later try succeeds"
    } else {
        "the runtime keeps only the latest failed try's error"
    };

    let mut attempts: Vec<Attempt> = (1..count)
        .map(|number| Attempt {
            number,
            outcome: AttemptOutcome::Failed,
            error: Known::unsupported(lost_error),
            finished_at: Known::unsupported(TRY_TIMES),
            retry_at: Known::unsupported(TRY_TIMES),
            started_at: None,
            source: Source::Derived,
        })
        .collect();
    let finished_at = Known::from_option(
        step.finished_at,
        Known::unknown("the entry ended, but the store has no finish time for it"),
    );
    attempts.push(match status {
        EntryStatus::Completed => Attempt {
            number: count,
            outcome: AttemptOutcome::Succeeded,
            error: Known::None,
            finished_at,
            retry_at: Known::None,
            started_at: None,
            source,
        },
        EntryStatus::Failed => Attempt {
            number: count,
            outcome: AttemptOutcome::FailedFinal,
            error: error.clone(),
            finished_at,
            retry_at: Known::None,
            started_at: None,
            source,
        },
        // The run ended before the retry: the try failed, and none followed.
        EntryStatus::Abandoned => Attempt {
            number: count,
            outcome: AttemptOutcome::Failed,
            error: error.clone(),
            finished_at: Known::unsupported(PENDING_TRY_END),
            retry_at: Known::None,
            started_at: None,
            source,
        },
        _ => Attempt {
            number: count,
            outcome: AttemptOutcome::FailedWillRetry,
            error: error.clone(),
            finished_at: Known::unsupported(PENDING_TRY_END),
            retry_at: Known::from_option(step.wake_at, Known::None),
            started_at: None,
            source,
        },
    });

    attempts
}

fn entry_output(run: &RunRow, step: &StepRow, policy: &PayloadPolicy) -> Payload {
    if !step.output_read {
        return Known::unsupported("`laravel::workflow::find` doesn't return entry outputs");
    }
    if is_purged(run) {
        return Known::unavailable(PURGED);
    }
    match entry_status(run, step) {
        EntryStatus::Pending => return Known::NotYet,
        EntryStatus::Abandoned => return Known::None,
        _ => {}
    }
    match &step.output {
        Some(output) => policy.payload(output),
        None => Known::None,
    }
}

fn entry_error(run: &RunRow, step: &StepRow, policy: &PayloadPolicy) -> Known<ErrorRecord> {
    match &step.error {
        Some(error) => Known::value(policy.error(error)),
        None if is_purged(run) && step.kind == "step" && step.status == "failed" => {
            Known::unavailable(PURGED)
        }
        None => Known::None,
    }
}

/// The run's journal, in the order the run first recorded each entry.
pub fn entries(
    run: &RunRow,
    steps: &[StepRow],
    scope: &Scope,
    policy: &PayloadPolicy,
) -> Vec<Entry> {
    let purged = is_purged(run);

    steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let error = entry_error(run, step, policy);
            let status = entry_status(run, step);

            Entry {
                id: entry_id(&step.kind, &step.name),
                index: place(run, index),
                kind: EntryKind::from_raw(&step.kind),
                kind_raw: step.kind.clone(),
                name: step.name.clone(),
                status,
                status_raw: step.status.clone(),
                tries: tries(step),
                started_at: step.started_at,
                finished_at: match step.finished_at {
                    Some(finished_at) => Known::value(finished_at),
                    None if status == EntryStatus::Pending => Known::NotYet,
                    None if status == EntryStatus::Abandoned => Known::None,
                    None => {
                        Known::unknown("the entry ended, but the store has no finish time for it")
                    }
                },
                wake_at: match status {
                    EntryStatus::Abandoned => Known::None,
                    _ => Known::from_option(step.wake_at, Known::None),
                },
                lapsed_wake_at: step.wake_at.filter(|_| status == EntryStatus::Abandoned),
                ended_by: ended_by(step, status, purged),
                timed_out: timed_out(step, purged),
                output: entry_output(run, step, policy),
                duration_ms: match (step.finished_at, run.finished_at) {
                    (Some(finished_at), _) => {
                        Known::value(duration_ms(step.started_at, finished_at))
                    }
                    (None, _) if status == EntryStatus::Pending => Known::NotYet,
                    (None, Some(ended_at)) if status == EntryStatus::Abandoned => {
                        Known::value(duration_ms(step.started_at, ended_at).max(0))
                    }
                    (None, None) if status == EntryStatus::Abandoned => {
                        Known::unknown("the run ended, but the store has no finish time for it")
                    }
                    (None, _) => {
                        Known::unknown("the entry ended, but the store has no finish time for it")
                    }
                },
                attempts: attempts(step, status, &error, scope.source),
                error,
                provenance: provenance(scope, Some(&scope.tables.steps), entry_key(run, step)),
            }
        })
        .collect()
}

/// The tokens the run waits on or waited on: one per wait or inbox entry, and one per token the
/// run owns without having waited on it yet.
///
/// What a row that wasn't read would say is unknown, because a table couldn't be read or the run owns
/// more tokens than Spinto reads. Then only `run.resumed`, which the waits table answers as a whole,
/// tells that a pending wait has no value yet.
pub fn waits(record: &RunRecord, scope: &Scope) -> Vec<WaitCondition> {
    let (run, steps) = (&record.run, &record.steps);
    let wait_rows = record.waits.as_deref();
    let resume_rows = record.resumes.as_deref();
    let resumes_whole = resume_rows.is_some()
        && !record
            .bounds
            .iter()
            .any(|bound| bound.id == "resumes" && bound.reason.is_some());
    let purged = is_purged(run);
    let ended = RunStatus::from_raw(&run.status).has_ended();
    let mut conditions = Vec::new();

    for step in steps.iter().filter(|step| is_wait(step)) {
        let token = match step.kind.as_str() {
            "inbox" => inbox_token(&step.name),
            _ => step.name.as_str(),
        };
        let number = value_number(&step.kind, &step.name);
        let wait_row = wait_rows.and_then(|rows| rows.iter().find(|row| row.token == token));
        let resume_row = resume_rows.and_then(|rows| value_for(step, rows));
        let delivered = wait_row
            .filter(|row| row.number == number)
            .and_then(|row| row.resumed_at);

        let state = match step.status.as_str() {
            "pending" if delivered.is_some() || resume_row.is_some() => WaitState::Resumed,
            "pending" if ended => WaitState::Abandoned,
            "pending" if run.resumed == Some(false) || wait_row.is_some() => WaitState::Waiting,
            "pending" => WaitState::Unknown,
            _ => match timed_out(step, purged) {
                Some(true) => WaitState::TimedOut,
                Some(false) => WaitState::Resumed,
                None => WaitState::Unknown,
            },
        };
        let resumed_at = match (resume_row, delivered, state) {
            (Some(row), _, _) => Known::value(row.created_at),
            (None, Some(at), _) => Known::value(at),
            (None, None, WaitState::Waiting) => Known::NotYet,
            (None, None, WaitState::TimedOut | WaitState::Abandoned) => Known::None,
            (None, None, WaitState::Unknown) if is_pending(step) => Known::unknown(TOKEN_UNREAD),
            (None, None, WaitState::Unknown) => Known::unavailable(PURGED),
            (None, None, _) if ended => Known::unavailable(
                "the store deletes a run's resume values when it ends; the entry's finishedAt is when the run read the value",
            ),
            (None, None, _) => Known::unavailable(
                "the store keeps a resume value only until the run reads it; the entry's finishedAt is when the run read it",
            ),
        };
        let provenance = match (resume_row, wait_row) {
            (Some(row), _) => self::provenance(
                scope,
                Some(&scope.tables.resumes),
                format!(
                    "run_id={}, token={}, number={}",
                    run.id, row.token, row.number
                ),
            ),
            (None, Some(row)) => self::provenance(
                scope,
                Some(&scope.tables.waits),
                format!("token={}", row.token),
            ),
            (None, None) => {
                self::provenance(scope, Some(&scope.tables.steps), entry_key(run, step))
            }
        };

        conditions.push(WaitCondition {
            token: token.to_owned(),
            kind: EntryKind::from_raw(&step.kind),
            entry_id: Known::value(entry_id(&step.kind, &step.name)),
            state,
            since: Known::value(step.started_at),
            timeout_at: match state {
                WaitState::Abandoned => Known::None,
                _ => Known::from_option(step.wake_at, Known::None),
            },
            resumed_at,
            provenance,
        });
    }

    for row in wait_rows.unwrap_or_default() {
        let waited = steps.iter().any(|step| {
            (step.kind == "wait" && step.name == row.token)
                || (step.kind == "inbox" && inbox_token(&step.name) == row.token)
        });
        if waited {
            continue;
        }
        let early = resume_rows
            .unwrap_or_default()
            .iter()
            .filter(|resume| resume.token == row.token)
            .map(|resume| resume.created_at)
            .min();
        // A token without an entry is one the run hasn't waited on, unless its entry wasn't read.
        let (entry_id, state, timeout_at) = match &run.cut {
            None => (Known::NotYet, WaitState::Claimed, Known::NotYet),
            Some(cut) => (
                Known::unknown(unread_entry(cut)),
                WaitState::Unknown,
                Known::unknown(unread_entry(cut)),
            ),
        };

        conditions.push(WaitCondition {
            token: row.token.clone(),
            kind: EntryKind::Unrecognized,
            entry_id,
            state,
            since: Known::unsupported("the store doesn't record when a run claimed a token"),
            timeout_at,
            resumed_at: Known::from_option(
                early,
                if resumes_whole {
                    Known::NotYet
                } else {
                    Known::unknown(TOKEN_UNREAD)
                },
            ),
            provenance: provenance(
                scope,
                Some(&scope.tables.waits),
                format!("token={}", row.token),
            ),
        });
    }

    conditions
}

/// One event before it's numbered: the time, then the order to break ties in.
struct Pending {
    at: Timestamp,
    order: (i64, u8),
    event: TimelineEvent,
}

/// The run's timeline: every stored time, with what happened then. Ordered by time, then by
/// journal order. Times still in the future are [`TimelineKind::Scheduled`] and never shown as
/// having happened. A run that has ended schedules nothing: its abandoned entries' wake-ups,
/// timeouts and retries no longer apply, so they aren't on it.
pub fn timeline(
    run: &RunRow,
    steps: &[StepRow],
    resume_rows: Option<&[ResumeRow]>,
    scope: &Scope,
    policy: &PayloadPolicy,
) -> Vec<TimelineEvent> {
    let now = scope.read_at;
    let purged = is_purged(run);
    let tables = &scope.tables;
    let mut events: Vec<Pending> = Vec::new();
    // Abandoned entries' events, with what they said while the entry was pending.
    let mut lapsed: Vec<(String, Option<String>)> = Vec::new();
    let mut push = |at: Timestamp,
                    order: (i64, u8),
                    kind: TimelineKind,
                    entry: Option<&StepRow>,
                    label: String,
                    detail: Option<String>,
                    field: String| {
        events.push(Pending {
            at,
            order,
            event: TimelineEvent {
                seq: 0,
                at,
                kind,
                entry_id: entry.map(|step| entry_id(&step.kind, &step.name)),
                label,
                detail,
                source: scope.source,
                field,
                earlier: None,
            },
        });
    };

    push(
        run.created_at,
        (-1, 0),
        TimelineKind::RunCreated,
        None,
        "Run created".into(),
        None,
        field(scope, &tables.runs, "created_at"),
    );

    if let Some(cut) = &run.cut {
        push(
            run.created_at,
            (-1, 1),
            TimelineKind::Gap,
            None,
            unread_label(cut),
            Some("The journal is longer than Spinto reads, so what these entries did isn't on this timeline.".into()),
            format!("{}.id", tables.steps),
        );
    }

    for (index, step) in steps.iter().enumerate() {
        let index = i64::try_from(index).unwrap_or(i64::MAX);
        let name = step.name.as_str();
        let started = field(scope, &tables.steps, "started_at");
        let finished = field(scope, &tables.steps, "finished_at");
        let wake = field(scope, &tables.steps, "wake_at");
        let count = tries(step);
        let last_error = step
            .error
            .as_deref()
            .map(|error| policy.error(error).first_line);
        let abandoned = entry_status(run, step) == EntryStatus::Abandoned;

        match step.kind.as_str() {
            "sleep" => {
                let scheduled = step
                    .wake_at
                    .map(|wake_at| format!("Scheduled to wake at {wake_at}."));
                let detail = if abandoned {
                    lapsed.push((entry_id(&step.kind, name), scheduled));
                    Some(ABANDONED.into())
                } else {
                    scheduled
                };
                push(
                    step.started_at,
                    (index, 0),
                    TimelineKind::SleepScheduled,
                    Some(step),
                    format!("Sleeping: {name}"),
                    detail,
                    started,
                );
                match (step.status.as_str(), step.finished_at, step.wake_at) {
                    ("completed", Some(finished_at), wake_at) => {
                        let detail = wake_at.map(|wake_at| {
                            format!(
                                "Woke {} ms after its scheduled time.",
                                duration_ms(wake_at, finished_at).max(0)
                            )
                        });
                        push(
                            finished_at,
                            (index, 1),
                            TimelineKind::EntryCompleted,
                            Some(step),
                            format!("Woke from {name}"),
                            detail,
                            finished,
                        );
                    }
                    ("pending", None, Some(wake_at)) if wake_at > now && !abandoned => {
                        push(
                            wake_at,
                            (index, 1),
                            TimelineKind::Scheduled,
                            Some(step),
                            format!("{name} ends"),
                            Some("Scheduled; it hasn't happened yet.".into()),
                            wake,
                        );
                    }
                    _ => {}
                }
            }
            "wait" | "inbox" => {
                let token = if step.kind == "inbox" {
                    inbox_token(name)
                } else {
                    name
                };
                let label = if step.kind == "inbox" {
                    format!("Reading {name}")
                } else {
                    format!("Waiting for {name}")
                };
                let scheduled = match step.wake_at {
                    Some(timeout) => format!("Times out at {timeout}."),
                    None => "No timeout: only a resume moves it on.".into(),
                };
                let detail = if abandoned {
                    lapsed.push((entry_id(&step.kind, name), Some(scheduled)));
                    ABANDONED.into()
                } else {
                    scheduled
                };
                push(
                    step.started_at,
                    (index, 0),
                    TimelineKind::EntryReached,
                    Some(step),
                    label,
                    Some(detail),
                    started,
                );
                match (step.status.as_str(), step.finished_at) {
                    ("completed", Some(finished_at)) => {
                        let arrived = resume_rows.and_then(|rows| {
                            rows.iter().find(|row| {
                                row.token == token
                                    && Some(row.number) == value_number(&step.kind, name)
                            })
                        });
                        let (kind, label, detail) = match timed_out(step, purged) {
                            Some(false) => (
                                TimelineKind::WaitResumed,
                                format!("Resumed {token}"),
                                Some(match arrived {
                                    Some(row) => format!("The value arrived at {}; the run read it at this time.", row.created_at),
                                    None => "The run read the resumed value at this time.".into(),
                                }),
                            ),
                            Some(true) => (
                                TimelineKind::WaitTimedOut,
                                format!("Timed out waiting for {token}"),
                                Some("No resume arrived before the timeout.".into()),
                            ),
                            None => (
                                TimelineKind::EntryCompleted,
                                format!("Stopped waiting for {token}"),
                                Some("The run's data was purged, so whether a resume or the timeout ended the wait is unknown.".into()),
                            ),
                        };
                        push(
                            finished_at,
                            (index, 1),
                            kind,
                            Some(step),
                            label,
                            detail,
                            finished,
                        );
                    }
                    ("pending", None) if !abandoned => {
                        if let Some(timeout) = step.wake_at.filter(|timeout| *timeout > now) {
                            push(
                                timeout,
                                (index, 1),
                                TimelineKind::Scheduled,
                                Some(step),
                                format!("Wait for {token} times out"),
                                Some("Scheduled; it hasn't happened yet.".into()),
                                wake,
                            );
                        }
                    }
                    _ => {}
                }
            }
            _ => {
                push(
                    step.started_at,
                    (index, 0),
                    TimelineKind::EntryReached,
                    Some(step),
                    format!("Reached {name}"),
                    None,
                    started,
                );
                match (step.status.as_str(), step.finished_at) {
                    ("completed", Some(finished_at)) => {
                        let detail = match count {
                            0 => Some(
                                "Recorded without running: a test replaced the step's output."
                                    .into(),
                            ),
                            1 => None,
                            // The earlier tries' own events come from Spinto's observations.
                            count => Some(format!("Succeeded on try {count}.")),
                        };
                        push(
                            finished_at,
                            (index, 1),
                            TimelineKind::EntryCompleted,
                            Some(step),
                            format!("Finished {name}"),
                            detail,
                            finished,
                        );
                    }
                    ("failed", Some(finished_at)) => {
                        let detail = match &last_error {
                            Some(error) => format!("Failed for good on try {count}: {error}"),
                            None => format!("Failed for good on try {count}."),
                        };
                        push(
                            finished_at,
                            (index, 1),
                            TimelineKind::EntryFailed,
                            Some(step),
                            format!("Failed {name}"),
                            Some(detail),
                            finished,
                        );
                    }
                    ("pending", None) if !abandoned => {
                        if let Some(wake_at) = step.wake_at {
                            let failed = match &last_error {
                                Some(error) => format!("Try {count} failed: {error}"),
                                None => format!("Try {count} failed."),
                            };
                            let (kind, detail) = if wake_at > now {
                                (
                                    TimelineKind::Scheduled,
                                    format!("{failed} Scheduled; it hasn't happened yet."),
                                )
                            } else {
                                (
                                    TimelineKind::RetryScheduled,
                                    format!(
                                        "{failed} The retry was due at this time; its result isn't recorded until the try ends."
                                    ),
                                )
                            };
                            push(
                                wake_at,
                                (index, 1),
                                kind,
                                Some(step),
                                format!("Retry {name} (try {})", count + 1),
                                Some(detail),
                                wake,
                            );
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    let status = RunStatus::from_raw(&run.status);
    if let Some(finished_at) = run.finished_at.filter(|_| status.has_ended()) {
        let error = run
            .error
            .as_deref()
            .map(|error| policy.error(error).first_line);
        let (kind, label) = match status {
            RunStatus::Completed => (TimelineKind::RunCompleted, "Run completed"),
            RunStatus::Failed => (TimelineKind::RunFailed, "Run failed"),
            _ => (TimelineKind::RunCancelled, "Run cancelled"),
        };
        push(
            finished_at,
            (i64::MAX, 0),
            kind,
            None,
            label.into(),
            error,
            field(scope, &tables.runs, "finished_at"),
        );
    } else if status == RunStatus::Pending
        && let Some(wake_at) = run.wake_at.filter(|wake_at| *wake_at > now)
    {
        push(
            wake_at,
            (i64::MAX, 0),
            TimelineKind::Scheduled,
            None,
            "Next advance".into(),
            Some("Scheduled; it hasn't happened yet.".into()),
            field(scope, &tables.runs, "wake_at"),
        );
    }

    // Until the run ended, an abandoned entry was pending, and its scheduled time still applied.
    let ended_at = run.finished_at.unwrap_or(now);
    for (id, detail) in lapsed {
        let reached = events.iter_mut().find(|pending| {
            pending.event.entry_id.as_deref() == Some(id.as_str())
                && pending.event.detail.as_deref() == Some(ABANDONED)
        });
        if let Some(pending) = reached {
            pending.event.earlier = Some(EarlierEvent {
                until: ended_at,
                kind: pending.event.kind,
                label: pending.event.label.clone(),
                detail,
            });
        }
    }

    events.sort_by_key(|pending| (pending.at, pending.order));

    events
        .into_iter()
        .enumerate()
        .map(|(seq, pending)| TimelineEvent {
            seq: u32::try_from(seq).unwrap_or(u32::MAX),
            ..pending.event
        })
        .collect()
}

/// What stands where the entries that weren't read would be.
pub(super) fn unread_label(cut: &JournalCut) -> String {
    match cut.unread() {
        1 => "1 earlier entry wasn't read".into(),
        unread => format!("{unread} earlier entries weren't read"),
    }
}

/// Where an unfinished run stands, in words that don't guess what comes next. A cut journal's says
/// so, whatever else it says.
pub fn frontier(run: &RunRow, steps: &[StepRow], now: Timestamp) -> Frontier {
    match &run.cut {
        Some(cut) => partly(
            frontier_read(run, steps, now),
            "This is from",
            cut,
            &unread_label(cut),
        ),
        None => frontier_read(run, steps, now),
    }
}

/// A frontier, and how much of the journal it or its graph `holds`.
fn partly(mut frontier: Frontier, holds: &str, cut: &JournalCut, others: &str) -> Frontier {
    if !frontier.label.ends_with('.') {
        frontier.label.push('.');
    }
    frontier.label.push_str(&format!(
        " {holds} the newest {} of the run's {} entries; {others}.",
        cut.read, cut.entries
    ));

    frontier
}

fn frontier_read(run: &RunRow, steps: &[StepRow], now: Timestamp) -> Frontier {
    let status = RunStatus::from_raw(&run.status);
    let current = current_entry(run, steps).map(|index| &steps[index]);

    match status {
        RunStatus::Completed => Frontier {
            kind: FrontierKind::Finished,
            label: "Completed".into(),
        },
        RunStatus::Failed => Frontier {
            kind: FrontierKind::Finished,
            label: "Failed".into(),
        },
        RunStatus::Cancelled => Frontier {
            kind: FrontierKind::Finished,
            label: "Cancelled".into(),
        },
        RunStatus::Pending => Frontier {
            kind: FrontierKind::Queued,
            label: match run.wake_at.filter(|wake_at| *wake_at > now) {
                Some(wake_at) => format!(
                    "Scheduled to advance at {wake_at}. The next step is unknown until it does."
                ),
                None => {
                    "Queued for a worker. The next step is unknown until a worker advances the run."
                        .into()
                }
            },
        },
        RunStatus::Running => {
            let retrying = current.filter(|step| {
                is_pending(step)
                    && step.kind == "step"
                    && step.wake_at.is_some_and(|wake_at| wake_at <= now)
            });
            let mut label = match retrying {
                Some(step) => format!(
                    "A worker is advancing the run, probably retrying {} (try {}). A try isn't recorded until it ends.",
                    step.name,
                    tries(step) + 1
                ),
                None => "A worker is advancing the run. A step may be running, but it isn't recorded until its try ends, so the next step is unknown.".into(),
            };
            if let Some(leased_until) = run.leased_until.filter(|leased_until| *leased_until < now)
            {
                label.push_str(&format!(
                    " The worker's lease expired at {leased_until}: the worker may have stopped, and the run waits for another worker to take it over."
                ));
            }
            Frontier {
                kind: FrontierKind::Running,
                label,
            }
        }
        RunStatus::Waiting => {
            let label = match (activity(run, steps, now), current) {
                (Activity::AwaitingWorker, _) => "A resume delivered the value the run waits for, and the run waits for a worker to read it. What comes next is unknown.".into(),
                (Activity::Overdue, _) => match run.wake_at {
                    Some(wake_at) => format!(
                        "Overdue: the run was due to wake at {wake_at} and no worker has advanced it. Its wake-up job is late or lost; `workflow:recover` dispatches it again."
                    ),
                    None => "Overdue.".into(),
                },
                (Activity::Sleeping, Some(step)) => match step.wake_at {
                    Some(wake_at) => format!(
                        "Sleeping at {} until {wake_at}. What comes next is unknown.",
                        step.name
                    ),
                    None => format!("Sleeping at {}. What comes next is unknown.", step.name),
                },
                (Activity::AwaitingResume, Some(step)) => {
                    let token = if step.kind == "inbox" {
                        inbox_token(&step.name)
                    } else {
                        step.name.as_str()
                    };
                    match step.wake_at {
                        Some(timeout) => format!(
                            "Waiting for {token}, or its timeout at {timeout}. What comes next is unknown."
                        ),
                        None => format!("Waiting for {token}. What comes next is unknown."),
                    }
                }
                (Activity::RetryScheduled, Some(step)) => match step.wake_at {
                    Some(wake_at) => format!(
                        "Waiting to retry {} (try {}) at {wake_at}.",
                        step.name,
                        tries(step) + 1
                    ),
                    None => format!("Waiting to retry {}.", step.name),
                },
                (Activity::Unknown, Some(step)) if may_be_resumed(run, steps) => format!(
                    "At {}. Its value may have arrived: Spinto couldn't read all of the run's tokens. What comes next is unknown.",
                    step.name
                ),
                _ if run.cut.as_ref().is_some_and(|cut| cut.pending_unread) => "Waiting, and the entry that says why may be one that wasn't read. What comes next is unknown.".into(),
                _ => "Waiting, but no pending entry says why. What comes next is unknown.".into(),
            };
            Frontier {
                kind: FrontierKind::Suspended,
                label,
            }
        }
        RunStatus::Unrecognized => Frontier {
            kind: FrontierKind::Suspended,
            label: format!("The run's status `{}` isn't one Spinto knows.", run.status),
        },
    }
}

/// The execution as observed: what ran, in what order, and what overlapped.
///
/// Entries go into columns in the order the run reached them. An entry that started before every
/// entry of the current column had finished overlapped them, so it shares their column on its own
/// lane. Each column's entries all finished before the next column's started. The graph ends at
/// `run:end` for an ended run, and at `run:frontier` for an unfinished one, never at a guessed
/// next step. A cut journal's graph starts with `run:unread`, so it never looks whole.
pub fn graph(run: &RunRow, steps: &[StepRow], now: Timestamp) -> ExecutionGraph {
    drawn(run, steps, frontier(run, steps, now))
}

fn drawn(run: &RunRow, steps: &[StepRow], frontier: Frontier) -> ExecutionGraph {
    let mut order: Vec<usize> = (0..steps.len()).collect();
    order.sort_by_key(|&index| (steps[index].started_at, index));

    let mut columns: Vec<Vec<usize>> = Vec::new();
    // The end of the latest-finishing entry in the current column; `None` while one hasn't finished.
    let mut column_end: Option<Option<Timestamp>> = None;
    for index in order {
        let step = &steps[index];
        let overlaps = match column_end {
            Some(None) => true,
            Some(Some(end)) => step.started_at < end,
            None => false,
        };
        if overlaps {
            columns.last_mut().expect("a column is open").push(index);
        } else {
            columns.push(vec![index]);
            column_end = Some(Some(step.started_at));
        }
        column_end = match (column_end, step.finished_at) {
            (Some(Some(end)), Some(finished_at)) => Some(Some(end.max(finished_at))),
            _ => Some(None),
        };
    }

    let ended = frontier.kind == FrontierKind::Finished;
    let mut nodes = vec![GraphNode {
        id: "run:start".into(),
        entry_index: None,
        kind: GraphNodeKind::Start,
        label: "Started".into(),
        status: None,
        column: 0,
        lane: 0,
    }];
    let mut edges = Vec::new();
    let mut previous = vec!["run:start".to_owned()];
    // The entries that weren't read stand between the start and the ones that were.
    if let Some(cut) = &run.cut {
        nodes.push(GraphNode {
            id: UNREAD.into(),
            entry_index: None,
            kind: GraphNodeKind::Frontier,
            label: unread_label(cut),
            status: None,
            column: 1,
            lane: 0,
        });
        edges.push(GraphEdge {
            from: "run:start".into(),
            to: UNREAD.into(),
            kind: GraphEdgeKind::ObservedSequence,
        });
        previous = vec![UNREAD.to_owned()];
    }
    let first_column = nodes.len();

    for (column, indexes) in columns.iter().enumerate() {
        let column = u32::try_from(column + first_column).unwrap_or(u32::MAX);
        let mut current = Vec::new();
        for (lane, &index) in indexes.iter().enumerate() {
            let step = &steps[index];
            let id = entry_id(&step.kind, &step.name);
            nodes.push(GraphNode {
                id: id.clone(),
                entry_index: Some(place(run, index)),
                kind: match EntryKind::from_raw(&step.kind) {
                    EntryKind::Sleep => GraphNodeKind::Sleep,
                    EntryKind::Wait => GraphNodeKind::Wait,
                    EntryKind::Inbox => GraphNodeKind::Inbox,
                    EntryKind::Step | EntryKind::Unrecognized => GraphNodeKind::Step,
                },
                label: step.name.clone(),
                status: Some(entry_status(run, step)),
                column,
                lane: u32::try_from(lane).unwrap_or(u32::MAX),
            });
            current.push(id);
        }
        for from in &previous {
            for to in &current {
                edges.push(GraphEdge {
                    from: from.clone(),
                    to: to.clone(),
                    kind: GraphEdgeKind::ObservedSequence,
                });
            }
        }
        previous = current;
    }

    let (id, kind, label) = if ended {
        ("run:end", GraphNodeKind::End, frontier.label.clone())
    } else {
        (
            "run:frontier",
            GraphNodeKind::Frontier,
            "Next step unknown".to_owned(),
        )
    };
    nodes.push(GraphNode {
        id: id.into(),
        entry_index: None,
        kind,
        label,
        status: None,
        column: u32::try_from(columns.len() + first_column).unwrap_or(u32::MAX),
        lane: 0,
    });
    for from in &previous {
        edges.push(GraphEdge {
            from: from.clone(),
            to: id.into(),
            kind: GraphEdgeKind::ObservedSequence,
        });
    }

    ExecutionGraph {
        nodes,
        edges,
        frontier,
    }
}

/// The names of the context values the run started with. A name that looks like a credential is
/// replaced by `[redacted N]`, as payload keys are. Hidden context values aren't named.
pub fn context_keys(run: &RunRow, payloads: &RunPayloads) -> Known<Vec<String>> {
    let Some(context) = payloads.context.as_deref() else {
        return Known::unsupported("`laravel::workflow::find` doesn't return a run's context");
    };
    if is_purged(run) {
        return Known::unavailable(PURGED);
    }
    let Ok(serde_json::Value::Object(context)) = serde_json::from_str::<serde_json::Value>(context)
    else {
        return Known::unknown("the stored context isn't a JSON object");
    };
    match context.get("logged") {
        Some(serde_json::Value::Object(logged)) => {
            let mut names = Names::default();
            Known::value(logged.keys().map(|key| names.show(key)).collect())
        }
        None => Known::value(Vec::new()),
        Some(_) => Known::unknown("the stored context's `logged` values aren't a JSON object"),
    }
}

/// Everything the run detail shows. Its only evidence check is which names were replaced; the
/// others need the runtime.
pub fn detail(record: &RunRecord, scope: &Scope, policy: &PayloadPolicy) -> RunDetail {
    let run = &record.run;
    let steps = &record.steps;
    let status = RunStatus::from_raw(&run.status);
    let purged = is_purged(run);
    let payloads = &record.payloads;

    let input = match payloads.input.as_deref() {
        None => Known::unsupported("`laravel::workflow::find` doesn't return a run's input"),
        Some(_) if purged => Known::unavailable(PURGED),
        Some(input) => policy.payload(input),
    };
    let output = match (status, payloads.output.as_deref()) {
        (RunStatus::Completed, _) if purged => Known::unavailable(PURGED),
        (RunStatus::Completed, Some(output)) => policy.payload(output),
        (RunStatus::Completed | RunStatus::Failed | RunStatus::Cancelled, _) => Known::None,
        (RunStatus::Unrecognized, _) => Known::unknown(format!(
            "the run's status `{}` isn't one Spinto knows",
            run.status
        )),
        _ => Known::NotYet,
    };

    // Where the run stands comes from its whole journal when Spinto has that, as on the run lists.
    let whole = run.cut.as_ref().and_then(|cut| {
        let read = steps.iter().map(StepRow::head);
        let steps: Vec<StepRow> = cut.earlier.clone()?.into_iter().chain(read).collect();

        Some((
            RunRow {
                cut: None,
                ..run.clone()
            },
            steps,
            cut,
        ))
    });
    let (at, journal) = whole
        .as_ref()
        .map_or((run, steps.as_slice()), |(run, steps, _)| (run, steps));
    let frontier = match &whole {
        Some((run, steps, cut)) => partly(
            frontier_read(run, steps, scope.read_at),
            "The graph shows",
            cut,
            "the ones before them aren't in it",
        ),
        None => frontier(run, steps, scope.read_at),
    };
    let summary = summary(at, journal, &record.attributes, scope, policy);

    RunDetail {
        facts: facts::of_record(record, summary.activity, scope),
        run: summary,
        input,
        output,
        error: failure(run, policy),
        context_keys: context_keys(run, payloads),
        entries: entries(run, steps, scope, policy),
        waits: waits(record, scope),
        timeline: timeline(run, steps, record.resumes.as_deref(), scope, policy),
        graph: drawn(run, steps, frontier),
        evidence: names_check(record, scope).into_iter().collect(),
    }
}
