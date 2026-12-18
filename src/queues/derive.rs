//! What queue records mean, decided from data alone: no I/O, no clock, no configuration reads.
//! [`Queues`](super::Queues) reads the rows and the runtime's answers and passes them in.

use std::collections::BTreeMap;

use laravel::queue::{Batch, QueueSizes};
use laravel::time::Timestamp;
use serde_json::Value;

use super::probes::{Asked, MAX_REMEMBERED, SIZES_TIMEOUT_SECONDS};
use super::rows::{BatchRow, FailedRow, QueueTarget};
use crate::contracts::admin::Action;
use crate::contracts::observations::Worker;
use crate::contracts::queues::{
    BatchMember, BatchState, BatchSummary, CloudLink, FailedJob, MemberStatus, Platform,
    PlatformKind, ProbeReason, ProbeState, QueueDepth, QueueProbe, SizeAccuracy, SizeSupport,
};
use crate::contracts::{CheckOutcome, EvidenceCheck, Known, Provenance, Source};
use crate::workflows::PayloadPolicy;
use crate::workflows::redaction::{Names, redact_text};

/// Laravel Cloud's dashboard, where Spinto links when `SPINTO_CLOUD_URL` isn't set.
pub const CLOUD_DASHBOARD: &str = "https://cloud.laravel.com";

/// Why every action Spinto lists is off.
pub const READ_ONLY: &str = "Spinto is read-only. Run the command instead.";

/// Where a queue record came from. `store` names the `config.queue` entry, such as `queue.failed`.
pub fn provenance(
    source: Source,
    store: String,
    connection: Option<String>,
    table: Option<String>,
    key: Option<String>,
    read_at: Timestamp,
) -> Provenance {
    Provenance {
        source,
        store,
        connection,
        table,
        key,
        read_at,
    }
}

/// A queue's depth from the driver's answer to `QueueManager::sizes`: `Ok(None)` when the driver
/// doesn't count its jobs, `Err` with the reason when there's no answer.
pub fn depth(
    target: &QueueTarget,
    answer: Result<Option<QueueSizes>, ProbeReason>,
    read_at: Timestamp,
) -> QueueDepth {
    let driver = target.driver.as_str();
    let accuracy = match (driver, &answer) {
        ("sync" | "discard", _) => absent(driver, ProbeReason::KeepsNoJobs),
        (_, Err(reason)) => absent(driver, *reason),
        (_, Ok(None)) => absent(driver, ProbeReason::DoesNotCount),
        (_, Ok(Some(sizes))) if sizes.approximate => Known::value(SizeAccuracy::Approximate),
        (_, Ok(Some(_))) => Known::value(SizeAccuracy::Exact),
    };
    let provenance = provenance(
        Source::RuntimeApi,
        format!("queue.connections.{}", target.connection),
        None,
        None,
        Some(format!(
            "QueueManager::sizes(\"{}\", \"{}\")",
            target.connection, target.queue
        )),
        read_at,
    );
    let counted = match (&accuracy, answer) {
        (Known::Value { .. }, Ok(Some(sizes))) => Some(sizes),
        _ => None,
    };
    let Some(sizes) = counted else {
        return QueueDepth {
            connection: target.connection.clone(),
            driver: target.driver.clone(),
            queue: target.queue.clone(),
            is_default: target.is_default,
            pending: recast(&accuracy),
            delayed: recast(&accuracy),
            reserved: recast(&accuracy),
            oldest_pending_at: recast(&accuracy),
            oldest_pending_age_ms: recast(&accuracy),
            accuracy,
            probe: None,
            provenance,
        };
    };

    let oldest_pending_at = match sizes.oldest_pending {
        Some(oldest) => Known::value(oldest),
        None if sizes.pending == 0 && !sizes.approximate => Known::None,
        None => Known::unsupported(format!(
            "the `{driver}` driver doesn't report when its oldest pending job was dispatched"
        )),
    };
    let oldest_pending_age_ms = match &oldest_pending_at {
        Known::Value { value } => {
            Known::value((read_at.as_millisecond() - value.as_millisecond()).max(0))
        }
        other => recast(other),
    };

    QueueDepth {
        connection: target.connection.clone(),
        driver: target.driver.clone(),
        queue: target.queue.clone(),
        is_default: target.is_default,
        accuracy,
        pending: Known::value(sizes.pending),
        delayed: Known::value(sizes.delayed),
        reserved: Known::value(sizes.reserved),
        oldest_pending_at,
        oldest_pending_age_ms,
        probe: None,
        provenance,
    }
}

/// A queue's depth from what Spinto remembers of asking its driver: the counts of the last answer,
/// with when it came, and whether it's still the driver's answer.
pub fn asked_depth(target: &QueueTarget, asked: &Asked, read_at: Timestamp) -> QueueDepth {
    let (answer, answered_at) = match (&asked.success, asked.failure) {
        (Some((_, None)), Some(failure)) => (Err(failure), asked.asked_at.unwrap_or(read_at)),
        (Some((at, sizes)), _) => (Ok(*sizes), *at),
        (None, failure) => (
            Err(failure.unwrap_or(ProbeReason::OutOfTime)),
            asked.asked_at.unwrap_or(read_at),
        ),
    };

    QueueDepth {
        probe: Some(probe(&target.driver, asked)),
        ..depth(target, answer, answered_at)
    }
}

/// What came of asking a driver, without its counts.
pub fn probe(driver: &str, asked: &Asked) -> QueueProbe {
    let (state, reason) = match (&asked.success, asked.failure) {
        _ if matches!(driver, "sync" | "discard") => {
            (ProbeState::Unsupported, Some(ProbeReason::KeepsNoJobs))
        }
        (_, Some(ProbeReason::NotCompiled)) => {
            (ProbeState::Unsupported, Some(ProbeReason::NotCompiled))
        }
        (Some((_, None)), None) => (ProbeState::Unsupported, Some(ProbeReason::DoesNotCount)),
        (Some((_, None)), failure) => (ProbeState::Unavailable, failure),
        (Some(_), None) if asked.fresh => (ProbeState::Fresh, None),
        (Some(_), failure) => (ProbeState::Stale, failure),
        (None, Some(ProbeReason::TimedOut | ProbeReason::Failed)) => {
            (ProbeState::Unavailable, asked.failure)
        }
        (None, failure) => (ProbeState::NotAsked, failure),
    };

    QueueProbe {
        state,
        asked_at: asked.asked_at,
        answered_at: asked.answered_at,
        last_success_at: asked
            .success
            .and_then(|(at, sizes)| sizes.is_some().then_some(at)),
        reason,
        detail: reason.map(|reason| probe_detail(driver, reason)),
    }
}

/// Why a driver's counts are stale or missing, from a fixed set of sentences. The driver's own error
/// can name hosts, accounts and credentials, so it goes to the application's log and nowhere else.
pub fn probe_detail(driver: &str, reason: ProbeReason) -> String {
    match reason {
        ProbeReason::TimedOut => {
            format!("the `{driver}` driver didn't answer within {SIZES_TIMEOUT_SECONDS} seconds")
        }
        ProbeReason::Failed => format!(
            "Spinto couldn't ask the `{driver}` driver; the application's log has the cause"
        ),
        ProbeReason::OutOfTime => {
            format!("Spinto ran out of time before the `{driver}` driver could answer")
        }
        ProbeReason::Paused => format!(
            "the `{driver}` driver just failed for another queue on this connection, so Spinto isn't asking it for more queues yet"
        ),
        ProbeReason::NoRoom => format!(
            "Spinto remembers at most {MAX_REMEMBERED} named queues of a connection, and all of this one's are being asked or hold the last counts of a driver that's down"
        ),
        ProbeReason::NotCompiled => format!(
            "the `{driver}` driver isn't compiled into the application: `laravel-rust` needs its `{}` feature",
            if driver == "cloud" { "sqs" } else { driver }
        ),
        ProbeReason::KeepsNoJobs if driver == "sync" => {
            "the `sync` driver keeps no jobs: each one runs in the process that dispatches it"
                .into()
        }
        ProbeReason::KeepsNoJobs => format!("the `{driver}` driver keeps no jobs: it drops them"),
        ProbeReason::DoesNotCount => format!("the `{driver}` driver doesn't count its jobs"),
    }
}

/// How a connection's driver counts, from its kind and from its last answer. Nothing is asked.
pub fn size_support(target: &QueueTarget, asked: &Asked) -> SizeSupport {
    let driver = target.driver.as_str();
    let probe = probe(driver, asked);
    let accuracy = match (&asked.success, probe.reason) {
        (Some((_, Some(sizes))), _) if sizes.approximate => Known::value(SizeAccuracy::Approximate),
        (Some((_, Some(_))), _) => Known::value(SizeAccuracy::Exact),
        (_, Some(reason)) => absent(driver, reason),
        (_, None) => match driver {
            "database" | "redis" => Known::value(SizeAccuracy::Exact),
            "sqs" | "cloud" => Known::value(SizeAccuracy::Approximate),
            _ => Known::unknown(format!(
                "the application registered the `{driver}` driver, so only its answer says how it counts"
            )),
        },
    };

    SizeSupport {
        connection: target.connection.clone(),
        driver: target.driver.clone(),
        accuracy,
        probe: Some(probe),
    }
}

/// The absence a reason stands for: unsupported when asking again can't change it.
fn absent<T>(driver: &str, reason: ProbeReason) -> Known<T> {
    let detail = probe_detail(driver, reason);
    match reason {
        ProbeReason::NotCompiled | ProbeReason::KeepsNoJobs | ProbeReason::DoesNotCount => {
            Known::unsupported(detail)
        }
        ProbeReason::TimedOut
        | ProbeReason::Failed
        | ProbeReason::OutOfTime
        | ProbeReason::Paused
        | ProbeReason::NoRoom => Known::unknown(detail),
    }
}

/// The same absence for another value type. A value becomes `none`.
fn recast<T, U>(known: &Known<T>) -> Known<U> {
    match known {
        Known::Value { .. } | Known::None => Known::None,
        Known::NotYet => Known::NotYet,
        Known::Unavailable { reason } => Known::unavailable(reason.clone()),
        Known::Redacted { reason } => Known::redacted(reason.clone()),
        Known::Unsupported { reason } => Known::unsupported(reason.clone()),
        Known::Unknown { reason } => Known::unknown(reason.clone()),
    }
}

/// Remove every `hidden_context` object, at any depth. The runtime stores the dispatcher's hidden
/// context values in clear text there, and neither their names nor their values may leave.
pub fn without_hidden_context(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("hidden_context");
            map.values_mut().for_each(without_hidden_context);
        }
        Value::Array(items) => items.iter_mut().for_each(without_hidden_context),
        _ => {}
    }
}

/// A command the dashboard shows instead of running.
pub fn command(key: &str, label: &str, cli: String) -> Action {
    Action {
        key: key.into(),
        label: label.into(),
        enabled: false,
        disabled_reason: Some(READ_ONLY.into()),
        cli_equivalent: Some(cli),
    }
}

/// A `failed_jobs` row as the dashboard shows it. The payload loses its `hidden_context`
/// entirely and its logged context values (their names stay in `contextKeys`, replaced as payload
/// keys are), then passes through the payload policy, and the job's name through the value
/// patterns.
pub fn failed_job(row: &FailedRow, policy: &PayloadPolicy, provenance: Provenance) -> FailedJob {
    let parsed = serde_json::from_str::<Value>(&row.payload).ok();
    let (name, context_keys, batch_id, payload) = match parsed {
        Some(Value::Object(mut payload)) => {
            let text = |key: &str| payload.get(key).and_then(Value::as_str).map(str::to_owned);
            let name = Known::from_option(
                text("display_name")
                    .or_else(|| text("job"))
                    .map(|name| policy.text(&name)),
                Known::unknown("the payload names no job"),
            );
            let batch_id = Known::from_option(text("batch"), Known::None);
            let context_keys = match payload.remove("context") {
                None => Known::value(Vec::new()),
                Some(Value::Object(context)) => {
                    let mut names = Names::default();
                    Known::value(context.keys().map(|key| names.show(key)).collect())
                }
                Some(_) => Known::unknown("the payload's `context` isn't a JSON object"),
            };
            let mut payload = Value::Object(payload);
            without_hidden_context(&mut payload);
            let shown = policy.payload(&payload.to_string());

            (name, context_keys, batch_id, shown)
        }
        Some(mut other) => {
            without_hidden_context(&mut other);
            let unknown = "the payload isn't a JSON object";

            (
                Known::unknown(unknown),
                Known::unknown(unknown),
                Known::unknown(unknown),
                policy.payload(&other.to_string()),
            )
        }
        None => {
            let unknown = "the stored payload isn't JSON";

            (
                Known::unknown(unknown),
                Known::unknown(unknown),
                Known::unknown(unknown),
                Known::unknown(unknown),
            )
        }
    };

    FailedJob {
        id: row.id,
        job_id: row.job_id.clone(),
        name,
        connection: row.connection.clone(),
        queue: row.queue.clone(),
        failed_at: row.failed_at,
        error: policy.error(&row.error),
        payload,
        context_keys,
        batch_id,
        actions: vec![
            command(
                "retry",
                "Retry the job",
                format!("queue:retry {}", row.job_id),
            ),
            command(
                "forget",
                "Delete the failed job",
                format!("queue:forget {}", row.job_id),
            ),
        ],
        provenance,
    }
}

/// Commands for the whole failed jobs list: for the `failed_jobs` table when the application
/// keeps failed jobs, and for Laravel Cloud's when it has a `cloud` connection.
pub fn failed_list_actions(kept: bool, cloud: bool) -> Vec<Action> {
    let mut actions = Vec::new();
    if kept {
        actions.push(command(
            "retry-all",
            "Retry every failed job",
            "queue:retry all".into(),
        ));
        actions.push(command(
            "flush",
            "Delete every failed job",
            "queue:flush".into(),
        ));
    }
    if cloud {
        actions.push(Action {
            key: "retry-cloud".into(),
            label: "Retry Laravel Cloud's failed jobs".into(),
            enabled: false,
            disabled_reason: Some(
                "Laravel Cloud's Queues page runs this command with the address of its failed jobs. Spinto is read-only."
                    .into(),
            ),
            cli_equivalent: Some("queue:retry <Laravel Cloud failed jobs URL>".into()),
        });
    }

    actions
}

/// Where a batch stands. A cancelled batch stays cancelled once its last job has run.
pub fn batch_state(cancelled_at: Option<Timestamp>, finished_at: Option<Timestamp>) -> BatchState {
    match (cancelled_at, finished_at) {
        (Some(_), _) => BatchState::Cancelled,
        (None, Some(_)) => BatchState::Finished,
        (None, None) => BatchState::InProgress,
    }
}

/// A `job_batches` row as the dashboard shows it. The application names a batch, so the name goes
/// through the value patterns.
pub fn batch_summary(row: &BatchRow, provenance: Provenance) -> BatchSummary {
    let count = |value: i64| u64::try_from(value).unwrap_or(0);
    let allow_failures = match serde_json::from_str::<Value>(&row.options) {
        // The runtime leaves the flag out when it's false.
        Ok(Value::Object(options)) => match options.get("allow_failures") {
            None => Known::value(false),
            Some(Value::Bool(allowed)) => Known::value(*allowed),
            Some(_) => Known::unknown("the batch's `allow_failures` option isn't true or false"),
        },
        _ => Known::unknown("the batch's options aren't a JSON object"),
    };

    BatchSummary {
        id: row.id.clone(),
        name: Known::from_option(row.name.as_deref().map(redact_text), Known::None),
        state: batch_state(row.cancelled_at, row.finished_at),
        total_jobs: count(row.total_jobs),
        // The runtime counts a failed job as pending until a retry succeeds.
        pending_jobs: count(row.pending_jobs).saturating_sub(count(row.failed_jobs)),
        failed_jobs: count(row.failed_jobs),
        processed_jobs: count(row.total_jobs).saturating_sub(count(row.pending_jobs)),
        allow_failures,
        created_at: row.created_at,
        cancelled_at: Known::from_option(row.cancelled_at, Known::None),
        finished_at: Known::from_option(row.finished_at, Known::NotYet),
        provenance,
    }
}

pub fn member(job_id: String, status: String) -> BatchMember {
    BatchMember {
        job_id,
        status: match status.as_str() {
            "pending" => MemberStatus::Pending,
            "succeeded" => MemberStatus::Succeeded,
            "failed" => MemberStatus::Failed,
            "skipped" => MemberStatus::Skipped,
            _ => MemberStatus::Unrecognized,
        },
        status_raw: status,
    }
}

/// The batch's commands: retrying its failed jobs, which `queue:retry-batch` refuses for a
/// cancelled batch, and pruning it once it has ended.
pub fn batch_actions(batch: &BatchSummary) -> Vec<Action> {
    let mut actions = Vec::new();
    if batch.failed_jobs > 0 && batch.state != BatchState::Cancelled {
        actions.push(command(
            "retry-batch",
            "Retry the batch's failed jobs",
            format!("queue:retry-batch {}", batch.id),
        ));
    }
    match batch.state {
        BatchState::Finished => actions.push(command(
            "prune",
            "Delete batches that finished over 24 hours ago",
            "queue:prune-batches --hours=24".into(),
        )),
        BatchState::Cancelled => actions.push(command(
            "prune",
            "Delete cancelled batches created over 24 hours ago",
            "queue:prune-batches --cancelled=24".into(),
        )),
        BatchState::InProgress => {}
    }

    actions
}

/// The commands that reach running workers: `queue:restart`, which each worker reads after its
/// current job, and `queue:pause` and `queue:continue`, for every queue at once and for each
/// `connection:queue` a worker that checked in works, in the order first seen.
pub fn worker_actions(workers: &[Worker]) -> Vec<Action> {
    let mut actions = vec![
        command(
            "restart",
            "Restart every worker after its current job",
            "queue:restart".into(),
        ),
        command("pause-all", "Pause every queue", "queue:pause --all".into()),
        command(
            "continue-all",
            "Continue every queue that queue:pause --all paused",
            "queue:continue --all".into(),
        ),
    ];
    let mut seen = std::collections::BTreeSet::new();
    for worker in workers {
        for queue in &worker.queues {
            let target = format!("{}:{queue}", worker.connection);
            if seen.insert(target.clone()) {
                actions.push(command(
                    &format!("pause:{target}"),
                    &format!("Pause {target}"),
                    format!("queue:pause {target}"),
                ));
                actions.push(command(
                    &format!("continue:{target}"),
                    &format!("Continue {target}"),
                    format!("queue:continue {target}"),
                ));
            }
        }
    }

    actions
}

/// What `laravel::queue::find_batch` returned for one batch, copied field by field.
///
/// `laravel-rust` 0.4 keeps `Batch`'s constructor for the framework, so a test can't build a
/// `Batch`. The comparison reads this copy instead, which a test can build, and the real `Batch`
/// is copied into it by [`RuntimeBatch::from`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeBatch {
    /// The name the batch was dispatched with, if any.
    pub name: Option<String>,
    /// The number of jobs in the batch.
    pub total_jobs: u64,
    /// The number of the batch's jobs that haven't succeeded or been skipped, failed ones included.
    pub pending_jobs: u64,
    /// The number of the batch's jobs that have failed for good.
    pub failed_jobs: u64,
    /// The number of the batch's jobs that have succeeded or been skipped.
    pub processed_jobs: u64,
    /// When the batch was dispatched.
    pub created_at: Timestamp,
    /// When the batch was cancelled, if it was.
    pub cancelled_at: Option<Timestamp>,
    /// When every job of the batch had run, if they have.
    pub finished_at: Option<Timestamp>,
}

impl From<&Batch> for RuntimeBatch {
    fn from(found: &Batch) -> Self {
        Self {
            name: found.name().map(str::to_owned),
            total_jobs: found.total_jobs(),
            pending_jobs: found.pending_jobs(),
            failed_jobs: found.failed_jobs(),
            processed_jobs: found.processed_jobs(),
            created_at: found.created_at(),
            cancelled_at: found.cancelled_at(),
            finished_at: found.finished_at(),
        }
    }
}

/// Whether `laravel::queue::find_batch` returns what Spinto read from `job_batches`.
pub fn batch_agreement(
    batch: &BatchSummary,
    found: &Result<Option<RuntimeBatch>, String>,
) -> EvidenceCheck {
    let check = |outcome, detail: String| EvidenceCheck {
        id: "runtime-agreement".into(),
        label: "Agrees with the runtime".into(),
        outcome,
        detail,
        source: Source::RuntimeApi,
    };
    let found = match found {
        Ok(Some(found)) => found,
        Ok(None) => {
            return check(
                CheckOutcome::Fail,
                format!(
                    "`job_batches` has batch {}, but `laravel::queue::find_batch` found no such batch.",
                    batch.id
                ),
            );
        }
        Err(error) => {
            return check(
                CheckOutcome::Blocked,
                format!("`laravel::queue::find_batch` failed: {error}"),
            );
        }
    };

    let mut differences = Vec::new();
    let mut differ = |field: &str, ours: String, theirs: String| {
        if ours != theirs {
            differences.push(format!("{field}: Spinto read {ours}, the runtime {theirs}"));
        }
    };
    // Both names as Spinto shows them, so a difference never prints the runtime's raw name.
    differ(
        "name",
        format!("{:?}", batch.name.as_value()),
        format!("{:?}", found.name.as_deref().map(redact_text)),
    );
    differ(
        "total jobs",
        batch.total_jobs.to_string(),
        found.total_jobs.to_string(),
    );
    // The runtime's pending count includes the failed jobs.
    differ(
        "pending jobs, failed included",
        (batch.pending_jobs + batch.failed_jobs).to_string(),
        found.pending_jobs.to_string(),
    );
    differ(
        "failed jobs",
        batch.failed_jobs.to_string(),
        found.failed_jobs.to_string(),
    );
    differ(
        "processed jobs",
        batch.processed_jobs.to_string(),
        found.processed_jobs.to_string(),
    );
    differ(
        "created at",
        batch.created_at.to_string(),
        found.created_at.to_string(),
    );
    differ(
        "cancelled at",
        format!("{:?}", batch.cancelled_at.as_value()),
        format!("{:?}", found.cancelled_at),
    );
    differ(
        "finished at",
        format!("{:?}", batch.finished_at.as_value()),
        format!("{:?}", found.finished_at),
    );

    if differences.is_empty() {
        check(
            CheckOutcome::Pass,
            format!(
                "`laravel::queue::find_batch` agrees with the `job_batches` row: {} jobs, {} pending, {} failed, {} processed, and the same name and times.",
                batch.total_jobs, batch.pending_jobs, batch.failed_jobs, batch.processed_jobs
            ),
        )
    } else {
        check(
            CheckOutcome::Fail,
            format!(
                "`laravel::queue::find_batch` disagrees with the `job_batches` row. {}.",
                differences.join("; ")
            ),
        )
    }
}

/// Whether the batch's counts match its member rows, the way the runtime keeps them together:
/// one member row per job, and the pending and failed counts equal to the pending and failed
/// members.
pub fn members_agreement(batch: &BatchSummary, by_status: &BTreeMap<String, u64>) -> EvidenceCheck {
    let members = |status: &str| by_status.get(status).copied().unwrap_or(0);
    let rows: u64 = by_status.values().sum();
    let unfinished = members("pending");
    let mut differences = Vec::new();
    if rows != batch.total_jobs {
        differences.push(format!(
            "{rows} member rows, {} total jobs",
            batch.total_jobs
        ));
    }
    if unfinished != batch.pending_jobs {
        differences.push(format!(
            "{unfinished} members pending, {} pending jobs",
            batch.pending_jobs
        ));
    }
    if members("failed") != batch.failed_jobs {
        differences.push(format!(
            "{} failed members, {} failed jobs",
            members("failed"),
            batch.failed_jobs
        ));
    }

    let (outcome, detail) = if differences.is_empty() {
        (
            CheckOutcome::Pass,
            format!(
                "`job_batch_jobs` agrees with the counts: {rows} member rows, {unfinished} of them pending, {} failed.",
                members("failed")
            ),
        )
    } else {
        (
            CheckOutcome::Fail,
            format!(
                "`job_batch_jobs` disagrees with the counts: {}.",
                differences.join("; ")
            ),
        )
    };

    EvidenceCheck {
        id: "members-agreement".into(),
        label: "Members agree with the counts".into(),
        outcome,
        detail,
        source: Source::QueueStore,
    }
}

/// A link to Laravel Cloud: the environment's page when `SPINTO_CLOUD_URL` is set.
pub fn cloud_link(configured: Option<&str>, label: &str) -> CloudLink {
    CloudLink {
        url: configured.unwrap_or(CLOUD_DASHBOARD).to_owned(),
        configured: configured.is_some(),
        label: label.into(),
    }
}

/// Where the application runs, from the signals Laravel Cloud sets: `LARAVEL_CLOUD=1`, and the
/// `cloud` queue connection that `LARAVEL_CLOUD_MANAGED_QUEUES_CONFIG` adds.
pub fn platform(laravel_cloud: bool, cloud_connection: bool, link: CloudLink) -> Platform {
    let mut signals = Vec::new();
    if laravel_cloud {
        signals.push("LARAVEL_CLOUD=1".to_owned());
    }
    if cloud_connection {
        signals.push(
            "a `cloud` queue connection, from LARAVEL_CLOUD_MANAGED_QUEUES_CONFIG".to_owned(),
        );
    }

    if signals.is_empty() {
        Platform {
            kind: PlatformKind::SelfHosted,
            signals,
            cloud: Known::unsupported(
                "the application isn't on Laravel Cloud: LARAVEL_CLOUD isn't set and there is no `cloud` queue connection",
            ),
        }
    } else {
        Platform {
            kind: PlatformKind::LaravelCloud,
            signals,
            cloud: Known::value(link),
        }
    }
}

/// Whether the application exports traces, from the variable that configures its exporter.
pub fn tracing(exporter: Option<&str>) -> Known<String> {
    match exporter {
        Some(variable) => Known::value(format!(
            "{variable} gives the trace exporter an endpoint. Traces leave the application only when it is built with laravel-rust's `opentelemetry` feature."
        )),
        None => Known::unsupported(
            "tracing isn't configured: neither OTEL_EXPORTER_OTLP_TRACES_ENDPOINT nor OTEL_EXPORTER_OTLP_ENDPOINT is set, or OTEL_SDK_DISABLED or OTEL_TRACES_EXPORTER=none turns the exporter off",
        ),
    }
}
