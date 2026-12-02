//! Workflow tools: runs, their journal steps, failures, waits, definitions and search, read
//! through [`Reader`] with the dashboard's records and redaction.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::schemars::JsonSchema;
use rmcp::{tool, tool_router};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::contracts::{RunDetail, RunFilters, Source};
use crate::mcp::server::{Answer, MAX_ID, SpintoMcp, failure, store_provenance};
use crate::mcp::{search, text};
use crate::workflows::Reader;

const CAPABILITIES: &str = "What this Spinto install can read: the workflow store and its tables, whether runs can be listed, \
whether step outputs are recorded, the store's attempt-history model (`tryCountAndLastError`: a try count and the last error per step; Spinto's observations add each try), \
the payload policy, and a check that the store's tables have the columns Spinto reads. Call it first when another tool's result looks incomplete.";

const OVERVIEW: &str = "Counts and durations over a time range, as the dashboard's overview shows them: runs created in the range by status, \
unfinished runs right now by what they are doing (queued, running, sleeping, awaiting resume, retry scheduled), steps with more than one try, \
p50/p95/max durations of runs that finished in the range, recent failures and recent runs. `aggregation` states exactly what each number counts. \
Counts come from stored rows; they are not sampled metrics, and tries cut short by a killed worker aren't counted.";

const LIST_RUNS: &str = "Lists runs newest first, one page at a time, with the dashboard's runs-explorer filters. \
Each run has its status as the runtime saved it, what it is doing now (`activity`), its current journal entry, that entry's tries, \
its last failure (redacted), attributes and provenance. Pass `nextCursor` back as `cursor` for the next page. \
`tries` counts finished tries only: a step that is running right now has no journal row yet, and a try cut short by a killed worker isn't counted.";

const GET_RUN: &str = "Fetches one run as the dashboard's run page shows it: summary, error, the names of its logged context values (never values), \
waits, evidence checks that tie the record to the runtime, and by default its journal entries. \
`facts` says, apart from the run's status, whether records are missing, what Spinto observed and whether the records agree with the runtime. \
A journal longer than Spinto reads has its newest entries; pass the `journal` bound's `nextCursor` as `journal_cursor` for a page of earlier ones. \
Add `payloads` to `include` for the redacted input, output and entry outputs, `timeline` for timestamped events, and `graph` for the observed execution graph. \
A step that is running right now has no journal row yet. The store keeps each step's try count and last error; the entries' `attempts` add the tries Spinto observed, \
each with its `source`, and the `observations` evidence check says what was merged. \
An abandoned entry's `lapsedWakeAt` was scheduled but no longer applies, because the run ended first. \
A timeline event's `earlier` is what the event said until `earlier.until`, before a later record changed it. \
Purged runs have no payloads.";

const GET_ENTRY: &str = "Inspects one step of a run: any journal entry (a step, sleep, wait or inbox value), by its ID (`kind:name`, such as `step:provision workspace`) or its index: \
status, tries, scheduled wake time, redacted output, last error, the wait it belongs to, and its timeline events. \
The runtime keeps one row per entry and overwrites it on each try; earlier tries' errors and times come from Spinto's observations when it observed them \
(each attempt's `source` says which, and an observed one has `startedAt`), and a step that is running right now has no entry until its try ends. \
In a journal longer than Spinto reads, an entry it can't find may be one it didn't read, and the answer says so. \
An abandoned entry's `lapsedWakeAt` was scheduled but no longer applies, because the run ended first; \
an event's `earlier` is what it said until `earlier.until`.";

const LIST_FAILURES: &str = "Lists the runs on the dashboard's Failures page, newest first, with each run's redacted error and the entry it stopped at. \
Same filters and paging as list_workflow_runs. A step that failed and will be tried again belongs to a run that is still waiting \
(activity `retryScheduled`, see list_waiting_workflows). The error is the last try's; inspect_workflow_step lists the earlier tries Spinto observed.";

const LIST_WAITING: &str = "Lists the runs on the dashboard's Waiting page, newest first: runs sleeping, awaiting a resume (with the tokens they wait for), \
or waiting out a retry backoff, each with `wakeAt`, when the runtime will advance it on its own. \
Same filters and paging as list_workflow_runs. Spinto can't resume a run; the application does that with `laravel::workflow::resume`.";

const LIST_WORKFLOWS: &str = "Lists the workflow names seen in the store, with run counts by status, first and last seen, \
and the entry names their runs reached, in first-reached order. Observed entries are what runs actually reached, not the workflow's declared steps.";

const SEARCH: &str = "Keyword search across run IDs (prefix), workflow names, attribute values, journal entry names and redacted error text. \
Case-insensitive substring match, not semantic search, and payloads are never searched. Bounded: it reads the workflow list, \
the store's own run-ID and attribute search, the newest run summaries and the journals of the newest runs; \
`scanned` says exactly how much it read, `complete` whether that covered every run, and `bounds` what a limit left out.";

/// A time range, as the dashboard's filters name it.
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[schemars(crate = "rmcp::schemars", inline)]
pub enum Range {
    #[serde(rename = "1h")]
    Hour,
    #[serde(rename = "24h")]
    Day,
    #[serde(rename = "7d")]
    Week,
    #[serde(rename = "30d")]
    Month,
    #[serde(rename = "all")]
    All,
}

impl Range {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Hour => "1h",
            Self::Day => "24h",
            Self::Week => "7d",
            Self::Month => "30d",
            Self::All => "all",
        }
    }
}

/// A run status, as the runtime saves it.
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(crate = "rmcp::schemars", inline)]
pub enum Status {
    Pending,
    Running,
    Waiting,
    Completed,
    Failed,
    Cancelled,
}

impl Status {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Running => "running",
            Self::Waiting => "waiting",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

/// A part of a run that `inspect_workflow_run` can add to its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(crate = "rmcp::schemars", inline)]
pub enum Include {
    Entries,
    Timeline,
    Graph,
    Payloads,
}

impl Include {
    pub(crate) const ALL: [Self; 4] = [Self::Entries, Self::Timeline, Self::Graph, Self::Payloads];
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
pub struct OverviewParams {
    /// The range counts cover: `1h`, `24h`, `7d`, `30d` or `all`. Defaults to `24h`.
    #[serde(default)]
    #[schemars(with = "Range", transform = optional)]
    pub range: Option<Range>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
pub struct ListRunsParams {
    /// Only runs with this status, as the runtime saved it.
    #[serde(default)]
    #[schemars(with = "Status", transform = optional)]
    pub status: Option<Status>,
    /// Only runs of this workflow, by its registered name, such as `customers.onboard`.
    #[serde(default)]
    #[schemars(with = "String", transform = optional)]
    pub workflow: Option<String>,
    /// Only runs with this attribute, written `name=value`, such as `customer=42`.
    #[serde(default)]
    #[schemars(with = "String", transform = optional)]
    pub attribute: Option<String>,
    /// A run ID prefix, or text matched against attribute values.
    #[serde(default)]
    #[schemars(with = "String", transform = optional)]
    pub search: Option<String>,
    /// Only runs created in this range: `1h`, `24h`, `7d`, `30d` or `all`. Defaults to `all`.
    #[serde(default)]
    #[schemars(with = "Range", transform = optional)]
    pub range: Option<Range>,
    /// The `nextCursor` of the previous page.
    #[serde(default)]
    #[schemars(with = "String", transform = optional)]
    pub cursor: Option<String>,
    /// Runs per page, from 1 to 100. Defaults to 20.
    #[serde(default)]
    #[schemars(with = "u32", range(min = 1, max = 100), transform = optional)]
    pub limit: Option<u32>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
pub struct FilteredListParams {
    /// Only runs of this workflow, by its registered name, such as `customers.onboard`.
    #[serde(default)]
    #[schemars(with = "String", transform = optional)]
    pub workflow: Option<String>,
    /// Only runs with this attribute, written `name=value`, such as `customer=42`.
    #[serde(default)]
    #[schemars(with = "String", transform = optional)]
    pub attribute: Option<String>,
    /// A run ID prefix, or text matched against attribute values.
    #[serde(default)]
    #[schemars(with = "String", transform = optional)]
    pub search: Option<String>,
    /// Only runs created in this range: `1h`, `24h`, `7d`, `30d` or `all`. Defaults to `all`.
    #[serde(default)]
    #[schemars(with = "Range", transform = optional)]
    pub range: Option<Range>,
    /// The `nextCursor` of the previous page.
    #[serde(default)]
    #[schemars(with = "String", transform = optional)]
    pub cursor: Option<String>,
    /// Runs per page, from 1 to 100. Defaults to 20.
    #[serde(default)]
    #[schemars(with = "u32", range(min = 1, max = 100), transform = optional)]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
pub struct GetRunParams {
    /// The run's ID, a UUID such as `019ad3c2-…`.
    pub run_id: String,
    /// What to add besides the summary, error, waits and evidence. Defaults to `["entries"]`.
    #[serde(default)]
    #[schemars(with = "Vec<Include>", transform = optional)]
    pub include: Option<Vec<Include>>,
    /// For a journal longer than the answer holds: a page of 100 earlier entries instead of the run,
    /// from the `nextCursor` of its `journal` bound or of the page before.
    #[serde(default)]
    #[schemars(with = "String", transform = optional)]
    pub journal_cursor: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
pub struct GetEntryParams {
    /// The run's ID.
    pub run_id: String,
    /// The entry's ID, `kind:name` such as `step:provision workspace`, or its index in the journal.
    pub entry_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
pub struct SearchParams {
    /// The text to look for, 2 to 200 characters.
    #[schemars(length(min = 2, max = 200))]
    pub query: String,
    /// The most matches to return, from 1 to 50. Defaults to 20.
    #[serde(default)]
    #[schemars(with = "u32", range(min = 1, max = 50), transform = optional)]
    pub limit: Option<u32>,
}

/// An optional parameter is simply absent: no `null` type, and no `null` default.
fn optional(schema: &mut rmcp::schemars::Schema) {
    schema.remove("default");
}

const DEFAULT_PAGE: u32 = 20;
const MAX_PAGE: u32 = 100;

fn filters(status: Option<Status>, params: FilteredListParams) -> RunFilters {
    RunFilters {
        status: status.map(|status| status.as_str().to_owned()),
        workflow: non_empty(params.workflow),
        search: non_empty(params.search),
        attribute: non_empty(params.attribute),
        range: Some(params.range.unwrap_or(Range::All).as_str().to_owned()),
        cursor: non_empty(params.cursor),
        per_page: Some(params.limit.unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE)),
    }
}

fn non_empty(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn run_id(tool: &str, id: &str) -> Result<String, Box<CallToolResult>> {
    let id = id.trim();

    if id.is_empty() || id.len() > MAX_ID {
        return Err(Box::new(failure(
            tool,
            "invalidArgument",
            "`run_id` must be a run's ID.".into(),
        )));
    }

    Ok(id.to_owned())
}

#[tool_router(router = workflow_tools, vis = "pub(super)")]
impl SpintoMcp {
    #[tool(
        name = "get_runtime_capabilities",
        description = CAPABILITIES,
        annotations(title = "Spinto capabilities", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn capabilities(&self) -> CallToolResult {
        self.answer("get_runtime_capabilities", async {
            let capabilities = Reader::new().capabilities().await?;
            let text = text::capabilities(&capabilities);

            Answer::new(store_provenance(Source::Derived, None), capabilities, text)
        })
        .await
    }

    #[tool(
        name = "get_workflow_overview",
        description = OVERVIEW,
        annotations(title = "Workflow overview", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn overview(&self, Parameters(params): Parameters<OverviewParams>) -> CallToolResult {
        let range = params.range.unwrap_or(Range::Day);

        self.answer("get_workflow_overview", async move {
            let overview = Reader::new().overview(range.as_str()).await?;
            let text = text::overview(&overview);

            Answer::new(store_provenance(Source::Derived, None), overview, text)
        })
        .await
    }

    #[tool(
        name = "list_workflow_runs",
        description = LIST_RUNS,
        annotations(title = "List runs", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn list_runs(&self, Parameters(params): Parameters<ListRunsParams>) -> CallToolResult {
        let filters = filters(
            params.status,
            FilteredListParams {
                workflow: params.workflow,
                attribute: params.attribute,
                search: params.search,
                range: params.range,
                cursor: params.cursor,
                limit: params.limit,
            },
        );

        self.answer("list_workflow_runs", async move {
            let page = Reader::new().runs(&filters).await?;
            let text = text::page("Runs", &page);

            Answer::new(
                store_provenance(Source::WorkflowStore, None),
                json!({ "filters": filters, "page": page }),
                text,
            )
        })
        .await
    }

    #[tool(
        name = "list_workflow_failures",
        description = LIST_FAILURES,
        annotations(title = "List failed runs", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn list_failures(
        &self,
        Parameters(params): Parameters<FilteredListParams>,
    ) -> CallToolResult {
        let filters = filters(None, params);

        self.answer("list_workflow_failures", async move {
            let page = Reader::new().failures(&filters).await?;
            let text = text::page("Failed runs", &page);

            Answer::new(
                store_provenance(Source::WorkflowStore, None),
                json!({ "filters": filters, "page": page }),
                text,
            )
        })
        .await
    }

    #[tool(
        name = "list_waiting_workflows",
        description = LIST_WAITING,
        annotations(title = "List waiting runs", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn list_waiting(
        &self,
        Parameters(params): Parameters<FilteredListParams>,
    ) -> CallToolResult {
        let filters = filters(None, params);

        self.answer("list_waiting_workflows", async move {
            let page = Reader::new().waiting(&filters).await?;
            let text = text::page("Waiting runs", &page);

            Answer::new(
                store_provenance(Source::WorkflowStore, None),
                json!({ "filters": filters, "page": page }),
                text,
            )
        })
        .await
    }

    #[tool(
        name = "list_workflow_definitions",
        description = LIST_WORKFLOWS,
        annotations(title = "List workflows", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn list_workflows(&self) -> CallToolResult {
        self.answer("list_workflow_definitions", async {
            let (definitions, bounds) = Reader::new().bounded_definitions().await?;
            let text = text::workflows(&definitions, &bounds);
            let mut answer = Answer::new(
                store_provenance(Source::WorkflowStore, None),
                definitions,
                text,
            )?;
            answer.bounds = bounds;

            Ok(answer)
        })
        .await
    }

    #[tool(
        name = "inspect_workflow_run",
        description = GET_RUN,
        annotations(title = "Get a run", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn get_run(&self, Parameters(params): Parameters<GetRunParams>) -> CallToolResult {
        let id = match run_id("inspect_workflow_run", &params.run_id) {
            Ok(id) => id,
            Err(invalid) => return *invalid,
        };
        let include = params.include.unwrap_or_else(|| vec![Include::Entries]);
        let journal_cursor = non_empty(params.journal_cursor);

        self.answer("inspect_workflow_run", async move {
            if let Some(cursor) = journal_cursor {
                let Some(mut page) = Reader::new()
                    .journal(&id, Some(&cursor), Some(MAX_PAGE))
                    .await?
                else {
                    return not_found(&id);
                };
                if !include.contains(&Include::Payloads) {
                    crate::exports::without_outputs(&mut page.items);
                }
                let text = text::journal(&id, &page);

                return Answer::new(
                    store_provenance(Source::WorkflowStore, Some(format!("run_id={id}"))),
                    json!({ "runId": id, "journal": page }),
                    text,
                );
            }
            let Some((detail, result)) = whole_run(&id, &include).await? else {
                return not_found(&id);
            };
            let text = text::run(&detail, &include);

            Answer::new(detail.run.provenance, result, text)
        })
        .await
    }

    #[tool(
        name = "inspect_workflow_step",
        description = GET_ENTRY,
        annotations(title = "Get a journal entry", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn get_entry(&self, Parameters(params): Parameters<GetEntryParams>) -> CallToolResult {
        let id = match run_id("inspect_workflow_step", &params.run_id) {
            Ok(id) => id,
            Err(invalid) => return *invalid,
        };
        let wanted = params.entry_id.trim().to_owned();

        self.answer("inspect_workflow_step", async move {
            let Some(detail) = Reader::new().run(&id).await? else {
                return not_found(&id);
            };
            let entry = detail
                .entries
                .iter()
                .find(|entry| entry.id == wanted || wanted.parse::<u32>().is_ok_and(|index| entry.index == index));

            let Some(entry) = entry else {
                let known: Vec<&str> = detail.entries.iter().map(|entry| entry.id.as_str()).collect();
                // A cut journal can't say that the run has no such entry.
                let unread = detail.entries.first().map_or(0, |first| first.index);
                let text = if unread > 0 {
                    format!(
                        "`{wanted}` isn't one of the newest {} entries of run {id}. {unread} earlier ones weren't read, so it may be one of them: page through them with inspect_workflow_run and journal_cursor.",
                        known.len(),
                    )
                } else { format!(
                    "Run {id} has no journal entry `{wanted}`. Its entries are: {}. A step that is running right now has no entry until its try ends.",
                    if known.is_empty() { "none yet".to_owned() } else { known.join(", ") },
                ) };
                let mut answer = Answer::new(detail.run.provenance.clone(), json!({ "runId": id, "entryId": wanted, "entries": known, "unread": unread }), text)?;
                answer.not_found = unread == 0;

                return Ok(answer);
            };

            let waits: Vec<_> = detail
                .waits
                .iter()
                .filter(|wait| wait.entry_id.as_value() == Some(&entry.id))
                .collect();
            let timeline: Vec<_> = detail
                .timeline
                .iter()
                .filter(|event| event.entry_id.as_deref() == Some(entry.id.as_str()))
                .collect();
            let text = text::entry(&detail, entry);

            Answer::new(
                entry.provenance.clone(),
                json!({ "runId": id, "run": detail.run, "entry": entry, "waits": waits, "timeline": timeline }),
                text,
            )
        })
        .await
    }

    #[tool(
        name = "search_workflows",
        description = SEARCH,
        annotations(title = "Search runs", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn search(&self, Parameters(params): Parameters<SearchParams>) -> CallToolResult {
        let query = params.query.trim().to_owned();

        if query.chars().count() < 2 || query.len() > 200 {
            return failure(
                "search_workflows",
                "invalidArgument",
                "`query` must be 2 to 200 characters.".into(),
            );
        }

        let limit = params
            .limit
            .unwrap_or(search::DEFAULT_LIMIT)
            .clamp(1, search::MAX_LIMIT) as usize;

        self.answer("search_workflows", async move {
            let outcome = search::search(&Reader::new(), &query, limit).await?;
            let text = text::search(&outcome);

            Answer::new(store_provenance(Source::Derived, None), outcome, text)
        })
        .await
    }
}

fn not_found(id: &str) -> laravel::Result<Answer> {
    let text = format!(
        "No run with ID `{id}` is in the workflow store. It may never have existed, or it was pruned."
    );
    let mut answer = Answer::new(
        store_provenance(Source::WorkflowStore, Some(format!("id={id}"))),
        json!({ "runId": id, "found": false }),
        text,
    )?;
    answer.not_found = true;

    Ok(answer)
}

/// A run with its declared behaviors, and the result made of it: what `inspect_workflow_run` and the
/// run's resource return.
pub(crate) async fn whole_run(
    id: &str,
    include: &[Include],
) -> laravel::Result<Option<(RunDetail, Value)>> {
    let Some(detail) = Reader::new().run(id).await? else {
        return Ok(None);
    };
    let detail = crate::checks::checked(detail).await?;
    let result = shape_run(&detail, include)?;

    Ok(Some((detail, result)))
}

/// The run as `inspect_workflow_run` returns it: the full record, less the parts the caller didn't ask
/// for, each named in `omitted` so a missing part never reads as an empty one.
fn shape_run(detail: &RunDetail, include: &[Include]) -> laravel::Result<Value> {
    let mut value = serde_json::to_value(detail)?;
    let mut omitted = Vec::new();
    let wants = |part| include.contains(&part);

    if let Value::Object(run) = &mut value {
        if !wants(Include::Payloads) {
            run.remove("input");
            run.remove("output");
            omitted.extend(["input", "output"]);
        }

        if wants(Include::Entries) {
            if !wants(Include::Payloads)
                && let Some(Value::Array(entries)) = run.get_mut("entries")
            {
                for entry in entries {
                    if let Value::Object(entry) = entry {
                        entry.remove("output");
                    }
                }
                omitted.push("entries[].output");
            }
        } else {
            run.remove("entries");
            omitted.push("entries");
        }

        if !wants(Include::Timeline) {
            run.remove("timeline");
            omitted.push("timeline");
        }

        if !wants(Include::Graph) {
            run.remove("graph");
            omitted.push("graph");
        }

        run.insert("omitted".into(), json!(omitted));
    }

    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::{Include, shape_run};

    #[test]
    fn the_default_answer_leaves_payloads_out_and_says_so() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/run-detail.failed.json"
        );
        let detail: crate::contracts::RunDetail =
            serde_json::from_str(&std::fs::read_to_string(path).expect("the fixture exists"))
                .expect("a run detail");

        let shaped = shape_run(&detail, &[Include::Entries]).expect("shapes");
        assert!(shaped.get("input").is_none() && shaped.get("output").is_none());
        assert!(
            shaped["entries"]
                .as_array()
                .expect("entries")
                .iter()
                .all(|entry| entry.get("output").is_none())
        );
        assert_eq!(
            shaped["omitted"],
            serde_json::json!(["input", "output", "entries[].output", "timeline", "graph"])
        );

        let everything = [
            Include::Entries,
            Include::Payloads,
            Include::Timeline,
            Include::Graph,
        ];
        let shaped = shape_run(&detail, &everything).expect("shapes");
        assert_eq!(shaped["omitted"], serde_json::json!([]));
        assert_eq!(
            shaped["input"],
            serde_json::to_value(&detail.input).expect("serializes")
        );
    }
}
