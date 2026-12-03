//! Queue tools: queue depth, failed jobs and one batch, read through [`Queues`] with the
//! dashboard's records and redaction. They read what the application keeps; Laravel Cloud's own
//! MCP server covers what Cloud manages (managed-queue failed jobs, pausing, purging, logs).

use std::fmt::Write;

use laravel::time::Timestamp;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::schemars::JsonSchema;
use rmcp::{tool, tool_router};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::contracts::queues::{
    BatchDetail, FailedJobFilters, FailedJobs, ProbeState, QueueCapabilities, QueueDepth,
    QueueProbe, SizeAccuracy,
};
use crate::contracts::{Known, Source};
use crate::mcp::server::{Answer, MAX_ID, SpintoMcp, failure};
use crate::mcp::text::{duration, known};
use crate::queues::{Queues, derive};

const LIST_QUEUES: &str = "Lists each configured queue connection's own queue with the driver's counts now: pending, delayed and reserved jobs, \
and when the oldest pending job was dispatched. `accuracy` says whether the driver counts exactly (database, redis) or estimates (sqs, cloud); \
a driver that keeps no jobs (sync, discard) or doesn't count them reports nothing, never 0. \
`probe.state` says whether the counts are the driver's answer now (`fresh`), an earlier one with its time (`stale`), or missing (`unavailable`, `unsupported`, `notAsked`) and why. \
The runtime can't list the queues in use, so name others in `queues` as `connection:queue`. While a connection is failing, Spinto asks it for no queue it hasn't asked for before.";

const LIST_FAILED_JOBS: &str = "Lists jobs that failed for good, newest first, from the application's `failed_jobs` table: job ID, name, connection, queue, failure time and redacted error. \
Payloads are left out unless `payloads` is true; hidden context is never returned. Each job lists the command that retries or deletes it (`queue:retry`, `queue:forget`); \
Spinto runs none of them. The `cloud` connection's failed jobs are in Laravel Cloud, not this table: `cloud` links there, and Laravel Cloud's own MCP server reads and retries them.";

const INSPECT_BATCH: &str = "Fetches one job batch: its state, its total, and its processed, pending (still to run) and failed job counts, which add up to the total, its members with their statuses, \
the commands that apply (`queue:retry-batch`, `queue:prune-batches`), and evidence checks that compare the batch tables with `laravel::queue::find_batch` and with the member rows. \
A failed member's job ID is its `jobId` in list_failed_jobs.";

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
pub struct ListQueuesParams {
    /// More queues to count, each `connection:queue`, such as `database:emails`. At most 20.
    #[serde(default)]
    #[schemars(with = "Vec<String>", transform = optional)]
    pub queues: Option<Vec<String>>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
pub struct ListFailedJobsParams {
    /// Only jobs that failed on this connection, such as `database`.
    #[serde(default)]
    #[schemars(with = "String", transform = optional)]
    pub connection: Option<String>,
    /// Only jobs that failed on this queue, such as `default`.
    #[serde(default)]
    #[schemars(with = "String", transform = optional)]
    pub queue: Option<String>,
    /// The `nextCursor` of the previous page.
    #[serde(default)]
    #[schemars(with = "String", transform = optional)]
    pub cursor: Option<String>,
    /// Jobs per page, from 1 to 100. Defaults to 20.
    #[serde(default)]
    #[schemars(with = "u32", range(min = 1, max = 100), transform = optional)]
    pub limit: Option<u32>,
    /// Include each job's redacted payload. Defaults to false.
    #[serde(default)]
    #[schemars(with = "bool", transform = optional)]
    pub payloads: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
pub struct InspectBatchParams {
    /// The batch's ID, a UUID such as `019ad3c2-…`.
    pub batch_id: String,
}

/// The most queues `list_queues` counts besides the connections' own.
const MAX_NAMED: usize = 20;

/// An optional parameter is simply absent: no `null` type, and no `null` default.
fn optional(schema: &mut rmcp::schemars::Schema) {
    schema.remove("default");
}

#[tool_router(router = queue_tools, vis = "pub(super)")]
impl SpintoMcp {
    #[tool(
        name = "list_queues",
        description = LIST_QUEUES,
        annotations(title = "Queue depth", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn list_queues(
        &self,
        Parameters(params): Parameters<ListQueuesParams>,
    ) -> CallToolResult {
        let mut named = Vec::new();
        let queues = params.queues.unwrap_or_default();
        if queues.len() > MAX_NAMED {
            return failure(
                "list_queues",
                "invalidArgument",
                format!("`queues` names more than {MAX_NAMED} queues. Ask in smaller groups."),
            );
        }
        for queue in queues {
            match queue.split_once(':') {
                Some((connection, name))
                    if !connection.trim().is_empty()
                        && !name.trim().is_empty()
                        && queue.len() <= MAX_ID =>
                {
                    named.push((connection.trim().to_owned(), name.trim().to_owned()));
                }
                _ => {
                    return failure(
                        "list_queues",
                        "invalidArgument",
                        format!("`{queue}` isn't `connection:queue`, such as `database:emails`."),
                    );
                }
            }
        }

        self.answer("list_queues", async move {
            let depths = Queues::new().depths_and(&named).await?;
            let text = depths.iter().map(depth_line).collect::<Vec<_>>().join("\n");
            let provenance = derive::provenance(
                Source::RuntimeApi,
                "queue.connections".into(),
                None,
                None,
                None,
                laravel::now().timestamp(),
            );

            Answer::new(provenance, depths, text)
        })
        .await
    }

    #[tool(
        name = "list_failed_jobs",
        description = LIST_FAILED_JOBS,
        annotations(title = "List failed jobs", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn list_failed_jobs(
        &self,
        Parameters(params): Parameters<ListFailedJobsParams>,
    ) -> CallToolResult {
        let filters = FailedJobFilters {
            connection: params.connection,
            queue: params.queue,
            cursor: params.cursor,
            per_page: Some(params.limit.unwrap_or(20).clamp(1, 100)),
        };
        let payloads = params.payloads.unwrap_or(false);

        self.answer("list_failed_jobs", async move {
            let failed = Queues::new().failed_jobs(&filters).await?;
            let text = failed_text(&failed);
            let config = laravel::config();
            let (connection, table) = match &config.queue.failed {
                laravel::config::queue::FailedJobs::Database(store) => {
                    (store.connection.clone(), Some(store.table.clone()))
                }
                _ => (None, None),
            };
            let provenance = derive::provenance(
                Source::QueueStore,
                "queue.failed".into(),
                connection,
                table,
                None,
                laravel::now().timestamp(),
            );
            let mut result = serde_json::to_value(&failed)?;
            if !payloads && let Some(Value::Array(items)) = result.pointer_mut("/page/value/items")
            {
                for item in items {
                    if let Value::Object(item) = item {
                        item.remove("payload");
                    }
                }
                result["omitted"] = json!(["page.value.items[].payload"]);
            }

            Answer::new(provenance, result, text)
        })
        .await
    }

    #[tool(
        name = "inspect_batch",
        description = INSPECT_BATCH,
        annotations(title = "Get a batch", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn inspect_batch(
        &self,
        Parameters(params): Parameters<InspectBatchParams>,
    ) -> CallToolResult {
        let id = params.batch_id.trim().to_owned();
        if id.is_empty() || id.len() > MAX_ID {
            return failure(
                "inspect_batch",
                "invalidArgument",
                "`batch_id` must be a batch's ID.".into(),
            );
        }

        self.answer("inspect_batch", async move {
            let Some(detail) = Queues::new().batch(&id).await? else {
                let config = laravel::config();
                let provenance = derive::provenance(
                    Source::QueueStore,
                    "queue.batches".into(),
                    config.queue.batches.connection.clone(),
                    Some(config.queue.batches.table.clone()),
                    Some(format!("id={id}")),
                    laravel::now().timestamp(),
                );
                let mut answer = Answer::new(
                    provenance,
                    json!({ "batchId": id, "found": false }),
                    format!(
                        "No batch with ID `{id}` is in the batch tables. It may never have existed, or `queue:prune-batches` deleted it."
                    ),
                )?;
                answer.not_found = true;

                return Ok(answer);
            };
            let text = batch_text(&detail);

            Answer::new(detail.batch.provenance.clone(), &detail, text)
        })
        .await
    }
}

fn time(timestamp: &Timestamp) -> String {
    timestamp.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn depth_line(depth: &QueueDepth) -> String {
    let counts = match &depth.accuracy {
        Known::Value { value } => {
            let oldest = match &depth.oldest_pending_age_ms {
                Known::Value { value } => format!("oldest pending {} ago", duration(*value)),
                Known::None => "nothing pending".to_owned(),
                other => format!("oldest pending {}", known(&strip(other))),
            };
            let accuracy = match value {
                SizeAccuracy::Exact => "exact",
                SizeAccuracy::Approximate => "approximate",
            };
            format!(
                "{} pending, {} delayed, {} reserved ({accuracy}), {oldest}{}",
                known(&depth.pending),
                known(&depth.delayed),
                known(&depth.reserved),
                depth.probe.as_ref().map(stale).unwrap_or_default(),
            )
        }
        other => format!("sizes {}", known(&strip(other))),
    };

    format!(
        "{}:{} ({} driver{}): {counts}.",
        depth.connection,
        depth.queue,
        depth.driver,
        if depth.is_default { ", default" } else { "" },
    )
}

/// What to add to counts the driver gave earlier, so they never read as its answer now.
fn stale(probe: &QueueProbe) -> String {
    match (probe.state, &probe.last_success_at) {
        (ProbeState::Stale, Some(at)) => format!(
            ". STALE: these counts are from {}{}",
            time(at),
            probe
                .detail
                .as_ref()
                .map(|detail| format!(", and since then {detail}"))
                .unwrap_or_default()
        ),
        _ => String::new(),
    }
}

/// The same absence without a value type, for [`known`].
fn strip<T>(value: &Known<T>) -> Known<String> {
    match value {
        Known::Value { .. } | Known::None => Known::None,
        Known::NotYet => Known::NotYet,
        Known::Unavailable { reason } => Known::unavailable(reason.clone()),
        Known::Redacted { reason } => Known::redacted(reason.clone()),
        Known::Unsupported { reason } => Known::unsupported(reason.clone()),
        Known::Unknown { reason } => Known::unknown(reason.clone()),
    }
}

fn failed_text(failed: &FailedJobs) -> String {
    let mut text = String::new();
    match &failed.page {
        Known::Value { value: page } => {
            let _ = writeln!(
                text,
                "Failed jobs, newest first: {} shown of {}.",
                page.items.len(),
                known(&page.total)
            );
            for job in &page.items {
                let _ = writeln!(
                    text,
                    "- {} {} on {}:{}, failed {}: {}",
                    job.job_id,
                    match &job.name {
                        Known::Value { value } => value.clone(),
                        other => known(&strip(other)),
                    },
                    job.connection,
                    job.queue,
                    time(&job.failed_at),
                    job.error.first_line
                );
            }
            if let Some(cursor) = &page.next_cursor {
                let _ = writeln!(text, "More: pass cursor `{cursor}`.");
            }
        }
        other => {
            let _ = writeln!(text, "Failed jobs: {}.", known(&strip(other)));
        }
    }
    if let Known::Value { value: cloud } = &failed.cloud {
        let _ = writeln!(
            text,
            "The `cloud` connection's failed jobs are in Laravel Cloud: {} ({}).",
            cloud.url, cloud.label
        );
    }
    let commands: Vec<&str> = failed
        .actions
        .iter()
        .filter_map(|action| action.cli_equivalent.as_deref())
        .collect();
    let _ = write!(
        text,
        "Commands (Spinto runs none): {}, and `queue:retry <job ID>` or `queue:forget <job ID>` for one job.",
        commands.join(", ")
    );

    text
}

fn batch_text(detail: &BatchDetail) -> String {
    let batch = &detail.batch;
    let mut text = String::new();
    let _ = writeln!(
        text,
        "Batch {} {}: {:?}, {} jobs, {} pending, {} failed, {} processed. Created {}, finished {}.",
        batch.id,
        match &batch.name {
            Known::Value { value } => format!("`{value}`"),
            _ => "(unnamed)".to_owned(),
        },
        batch.state,
        batch.total_jobs,
        batch.pending_jobs,
        batch.failed_jobs,
        batch.processed_jobs,
        time(&batch.created_at),
        match &batch.finished_at {
            Known::Value { value } => time(value),
            other => known(&strip(other)),
        },
    );
    let members: Vec<String> = detail
        .members
        .iter()
        .map(|member| format!("{} {}", member.job_id, member.status_raw))
        .collect();
    let _ = writeln!(text, "Members: {}.", members.join(", "));
    for check in &detail.evidence {
        let _ = writeln!(
            text,
            "Check {}: {:?}. {}",
            check.id, check.outcome, check.detail
        );
    }
    let commands: Vec<&str> = detail
        .actions
        .iter()
        .filter_map(|action| action.cli_equivalent.as_deref())
        .collect();
    let _ = write!(
        text,
        "Commands (Spinto runs none): {}.",
        if commands.is_empty() {
            "none apply".to_owned()
        } else {
            commands.join(", ")
        }
    );

    text
}

/// The queue part of `get_runtime_capabilities`' text.
pub(crate) fn capabilities_text(capabilities: &QueueCapabilities) -> String {
    let mut text = String::new();
    let sizes: Vec<String> = capabilities
        .sizes
        .iter()
        .map(|size| {
            format!(
                "{} ({}): {}{}",
                size.connection,
                size.driver,
                match &size.accuracy {
                    Known::Value {
                        value: SizeAccuracy::Exact,
                    } => "exact".to_owned(),
                    Known::Value {
                        value: SizeAccuracy::Approximate,
                    } => "approximate".to_owned(),
                    other => known(&strip(other)),
                },
                match &size.probe {
                    Some(probe)
                        if probe.state == ProbeState::NotAsked && probe.asked_at.is_some() =>
                        " by its kind, being asked now",
                    Some(probe) if probe.state == ProbeState::NotAsked =>
                        " by its kind, not asked yet (list_queues asks it)",
                    _ => "",
                }
            )
        })
        .collect();
    let _ = writeln!(text, "Queue sizes: {}.", sizes.join("; "));
    let table = |source: &Known<crate::contracts::queues::TableSource>| match source {
        Known::Value { value } => format!(
            "{} ({:?}: {}{})",
            value.tables.join(", "),
            value.schema.outcome,
            value.schema.detail,
            if value.schema.missing.is_empty() {
                String::new()
            } else {
                format!(" Missing: {}.", value.schema.missing.join(", "))
            }
        ),
        other => known(&strip(other)),
    };
    let _ = writeln!(text, "Failed jobs: {}.", table(&capabilities.failed_jobs));
    let _ = writeln!(
        text,
        "Laravel Cloud failed jobs: {}.",
        match &capabilities.cloud_failed_jobs {
            Known::Value { value } => value.url.clone(),
            other => known(&strip(other)),
        }
    );
    let _ = writeln!(text, "Batches: {}.", table(&capabilities.batches));
    let _ = writeln!(text, "Job history: {}.", table(&capabilities.job_history));
    let _ = writeln!(text, "Tracing: {}.", known(&capabilities.tracing));
    let _ = write!(
        text,
        "Platform: {:?}{}.",
        capabilities.platform.kind,
        if capabilities.platform.signals.is_empty() {
            String::new()
        } else {
            format!(" ({})", capabilities.platform.signals.join(", "))
        }
    );

    text
}
