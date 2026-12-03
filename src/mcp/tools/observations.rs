//! Observation tools: job history, queue workers and a run's attempt tree, read through
//! [`Reader`] from what Spinto's own observer recorded, with the same redaction as the pages.
//! Run tools already include observed tries, because the reader merges them into each run.

use std::fmt::Write as _;

use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::schemars::JsonSchema;
use rmcp::{tool, tool_router};
use serde::Deserialize;
use serde_json::json;

use super::workflows::Range;
use crate::contracts::Known;
use crate::contracts::observations::{AttemptTree, JobAttempt, JobHistory, Workers};
use crate::mcp::server::{Answer, MAX_ID, SpintoMcp, failure};
use crate::mcp::text::{bounds, duration, known};
use crate::observations::JobFilters;
use crate::workflows::Reader;

const OBSERVED: &str = "Spinto records these itself, from the moment it is installed, and keeps them for `SPINTO_RETENTION_DAYS` (7 by default): \
nothing before installation or past retention, nothing from processes without Spinto, and nothing for jobs on the sync connection.";

const LIST_JOBS: &str = "Lists queued job attempts newest first, as Spinto's observer recorded them when a worker settled each one: \
job (`connection:id`), attempt number, name, queue, outcome as the queue reported it, duration, the workflow runs it advanced, and a trace link when the host exports traces. \
Pass `nextCursor` back as `cursor` for the next page: the pages together hold every attempt once, even when many ended at the same time. \
A job put back on its queue after it failed counts from 1 again, so one job can have two attempts with the same number. \
Also returns throughput for the range: attempts by name and outcome, attempts per minute and duration percentiles, with `aggregation` saying exactly what was counted. \
A worker that was killed never settles its attempt, so such an attempt appears only in inspect_job and inspect_run_attempts.";

const GET_JOB: &str = "Fetches everything Spinto observed of one queued job by `connection:id` (as list_job_history and inspect_run_attempts show it): \
its attempts in order, including attempt numbers Spinto never saw (marked `derived`), the error it failed with for good, and the workflow runs each attempt advanced.";

const LIST_WORKERS: &str = "Lists the queue worker processes that checked in with Spinto: host, process ID, connection, queues, when each started and was last seen, \
and whether it is still seen. A worker checks in every 30 seconds and is `notSeen` once it misses two check-ins: stopped, killed or stalled. \
This is Spinto's own observation; the runtime keeps no list of workers.";

const GET_ATTEMPTS: &str = "Shows one workflow run's observed work, nested: each queued job attempt that worked on it, the advance inside that attempt, \
and the step tries inside the advance, with times, outcomes, redacted errors and trace links. \
It includes tries a killed worker cut short (`interrupted`), which the runtime doesn't count, and lists `gaps`: tries the runtime counted that Spinto never saw.";

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
pub struct ListJobsParams {
    /// Only jobs with this registered name, such as `laravel.workflow.advance.v1`.
    #[serde(default)]
    #[schemars(with = "String", transform = optional)]
    pub name: Option<String>,
    /// Only jobs on this queue.
    #[serde(default)]
    #[schemars(with = "String", transform = optional)]
    pub queue: Option<String>,
    /// Only attempts with this outcome, such as `succeeded`, `released`, `retrying` or `failed`.
    #[serde(default)]
    #[schemars(with = "String", transform = optional)]
    pub outcome: Option<String>,
    /// Only attempts that ended in this range, which throughput also covers: `1h`, `24h`, `7d`,
    /// `30d` or `all`. Defaults to `24h`.
    #[serde(default)]
    #[schemars(with = "Range", transform = optional)]
    pub range: Option<Range>,
    /// The `nextCursor` of the previous page, as it is. Any other text is refused.
    #[serde(default)]
    #[schemars(with = "String", transform = optional)]
    pub cursor: Option<String>,
    /// Attempts per page, from 1 to 100. Defaults to 20.
    #[serde(default)]
    #[schemars(with = "u32", range(min = 1, max = 100), transform = optional)]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
pub struct GetJobParams {
    /// The job, `connection:id`, such as `database:42`.
    pub job: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
pub struct GetAttemptsParams {
    /// The run's ID.
    pub run_id: String,
}

/// An optional parameter is simply absent: no `null` type, and no `null` default.
fn optional(schema: &mut rmcp::schemars::Schema) {
    schema.remove("default");
}

fn argument(tool: &str, name: &str, value: &str) -> Result<String, Box<CallToolResult>> {
    let value = value.trim();
    if value.is_empty() || value.len() > MAX_ID {
        return Err(Box::new(failure(
            tool,
            "invalidArgument",
            format!("`{name}` must be given, at most {MAX_ID} characters."),
        )));
    }

    Ok(value.to_owned())
}

fn attempt_line(attempt: &JobAttempt) -> String {
    let mut line = format!(
        "{} attempt {}: {}",
        attempt.job,
        attempt.attempt,
        known(&attempt.outcome)
    );
    if let Known::Value { value } = &attempt.name {
        let _ = write!(line, ", {value}");
    }
    if let Some(ms) = attempt.duration_ms.as_value() {
        let _ = write!(line, ", took {}", duration(*ms));
    }
    match &attempt.error {
        Known::Value { value } => {
            let _ = write!(line, ", error: {}", value.first_line);
        }
        Known::None | Known::NotYet => {}
        other => {
            let _ = write!(line, ", error {}", known(&strip(other)));
        }
    }
    if !attempt.runs.is_empty() {
        let _ = write!(line, ", advanced run {}", attempt.runs.join(", "));
    }
    if let Known::Value { value } = &attempt.trace {
        let _ = write!(line, ", trace {}", value.trace_id);
    }

    line
}

fn job_text(history: &JobHistory) -> String {
    let mut text = format!(
        "Job {} ({}), {} observed attempts.\n",
        history.job,
        known(&history.name),
        history.attempts.len()
    );
    for attempt in &history.attempts {
        let _ = writeln!(text, "- {}", attempt_line(attempt));
    }
    if let Some(error) = history.failed.as_value() {
        let _ = writeln!(text, "Failed for good: {}", error.first_line);
    }

    let mut text = text.trim_end().to_owned();
    bounds(&mut text, &history.bounds);

    text
}

fn workers_text(workers: &Workers) -> String {
    let mut text = format!(
        "{} queue workers checked in (every {} s; not seen after two missed check-ins).\n",
        workers.workers.len(),
        workers.check_in_seconds
    );
    for worker in &workers.workers {
        let _ = writeln!(
            text,
            "- {} pid {} ({}: {}): {}, started {}, last seen {}",
            worker.host,
            worker.pid,
            worker.connection,
            worker.queues.join(", "),
            match worker.liveness {
                crate::contracts::observations::WorkerLiveness::Seen => "seen",
                crate::contracts::observations::WorkerLiveness::NotSeen => "not seen",
            },
            worker.started_at,
            worker.last_seen_at
        );
    }

    let mut text = text.trim_end().to_owned();
    bounds(&mut text, &workers.bounds);

    text
}

fn tree_text(tree: &AttemptTree) -> String {
    let mut text = format!("Run {}: observed work, nested.\n", tree.run_id);
    for job_attempt in &tree.job_attempts {
        let heading = match &job_attempt.attempt {
            Known::Value { value } => attempt_line(value),
            other => format!("Outside a queued job: {}", known(&strip(other))),
        };
        let _ = writeln!(text, "- {heading}");
        for advance in &job_attempt.advances {
            let took = advance
                .duration_ms
                .as_value()
                .map(|ms| format!(", took {}", duration(*ms)))
                .unwrap_or_default();
            let _ = writeln!(
                text,
                "  - advance of {}: {}{took}",
                advance.workflow,
                known(&advance.outcome)
            );
            for step in &advance.tries {
                let outcome = match &step.outcome {
                    Known::Value { value } => serde_json::to_value(value)
                        .ok()
                        .and_then(|value| value.as_str().map(str::to_owned))
                        .unwrap_or_default(),
                    other => known(&strip(other)),
                };
                let error = step
                    .error
                    .as_value()
                    .map(|error| format!(": {}", error.first_line))
                    .unwrap_or_default();
                let _ = writeln!(
                    text,
                    "    - {} try {}: {outcome}{error}",
                    step.name, step.attempt
                );
            }
        }
    }
    for gap in &tree.gaps {
        let _ = writeln!(text, "Gap: {gap}");
    }

    text.trim_end().to_owned()
}

/// The same absence, without a value type, for [`known`].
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

#[tool_router(router = observation_tools, vis = "pub(super)")]
impl SpintoMcp {
    #[tool(
        name = "list_job_history",
        description = LIST_JOBS,
        annotations(title = "Job history", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn list_jobs(&self, Parameters(params): Parameters<ListJobsParams>) -> CallToolResult {
        let range = params.range.unwrap_or(Range::Day).as_str();
        let filters = JobFilters {
            name: params.name,
            queue: params.queue,
            outcome: params.outcome,
            range: Some(range.to_owned()),
            cursor: params.cursor,
            per_page: Some(params.limit.unwrap_or(20).clamp(1, 100)),
        };

        self.answer("list_job_history", async move {
            let reader = Reader::new();
            let page = reader.job_attempts(&filters).await?;
            let throughput = reader.job_throughput(range).await?;
            let mut text = format!(
                "{} job attempts ended since {} ({} a minute). {OBSERVED}\n",
                throughput.attempts, throughput.since, throughput.per_minute
            );
            for attempt in &page.items {
                let _ = writeln!(text, "- {}", attempt_line(attempt));
            }
            if let Some(cursor) = &page.next_cursor {
                let _ = writeln!(text, "More: pass cursor `{cursor}`.");
            }
            let mut text = text.trim_end().to_owned();
            bounds(&mut text, &page.bounds);
            bounds(&mut text, &throughput.bounds);
            let provenance = crate::contracts::Provenance {
                source: crate::contracts::Source::Observation,
                store: "spinto".into(),
                connection: None,
                table: Some(crate::observations::rows::OBSERVATIONS.into()),
                key: None,
                read_at: throughput.until,
            };

            Answer::new(
                provenance,
                json!({ "page": page, "throughput": throughput }),
                text,
            )
        })
        .await
    }

    #[tool(
        name = "inspect_job",
        description = GET_JOB,
        annotations(title = "Get a job", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn get_job(&self, Parameters(params): Parameters<GetJobParams>) -> CallToolResult {
        let job = match argument("inspect_job", "job", &params.job) {
            Ok(job) => job,
            Err(invalid) => return *invalid,
        };

        self.answer("inspect_job", async move {
            let Some(history) = Reader::new().job(&job).await? else {
                let mut answer = Answer::new(
                    crate::contracts::Provenance {
                        source: crate::contracts::Source::Observation,
                        store: "spinto".into(),
                        connection: None,
                        table: Some(crate::observations::rows::OBSERVATIONS.into()),
                        key: Some(format!("subject={job}")),
                        read_at: Reader::new().now(),
                    },
                    json!({ "job": job, "found": false }),
                    format!("Spinto observed nothing of job `{job}`. {OBSERVED}"),
                )?;
                answer.not_found = true;

                return Ok(answer);
            };
            let text = job_text(&history);

            Answer::new(history.provenance.clone(), history, text)
        })
        .await
    }

    #[tool(
        name = "list_queue_workers",
        description = LIST_WORKERS,
        annotations(title = "Queue workers", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn list_workers(&self) -> CallToolResult {
        self.answer("list_queue_workers", async {
            let workers = Reader::new().workers().await?;
            let text = workers_text(&workers);

            Answer::new(workers.provenance.clone(), workers, text)
        })
        .await
    }

    #[tool(
        name = "inspect_run_attempts",
        description = GET_ATTEMPTS,
        annotations(title = "Run attempt tree", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn get_attempts(
        &self,
        Parameters(params): Parameters<GetAttemptsParams>,
    ) -> CallToolResult {
        let id = match argument("inspect_run_attempts", "run_id", &params.run_id) {
            Ok(id) => id,
            Err(invalid) => return *invalid,
        };

        self.answer("inspect_run_attempts", async move {
            let Some(tree) = Reader::new().attempt_tree(&id).await? else {
                let mut answer = Answer::new(
                    crate::mcp::server::store_provenance(
                        crate::contracts::Source::WorkflowStore,
                        Some(format!("id={id}")),
                    ),
                    json!({ "runId": id, "found": false }),
                    format!(
                        "Neither the workflow store nor Spinto's observations know run `{id}`."
                    ),
                )?;
                answer.not_found = true;

                return Ok(answer);
            };
            let text = tree_text(&tree);

            Answer::new(tree.provenance.clone(), tree, text)
        })
        .await
    }
}
