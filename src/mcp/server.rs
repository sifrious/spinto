use std::future::Future;

use laravel::Application;
use laravel::config::workflow::StoreConfig;
use laravel::context::Context;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CacheScope, CallToolResult, ContentBlock, Implementation, ListResourceTemplatesResult,
    ListResourcesResult, PaginatedRequestParams, ProtocolVersion, ReadResourceRequestParams,
    ReadResourceResponse, ReadResourceResult, Resource, ResourceContents, ResourceTemplate,
    ServerCapabilities, ServerConfig,
};
use rmcp::schemars::JsonSchema;
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, tool, tool_handler, tool_router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{search, text};
use crate::contracts::{CONTRACT_VERSION, Provenance, RunDetail, RunFilters, Source};
use crate::workflows::{Reader, ReaderError};

/// What the workflow runtime records and what it doesn't. Every agent reads this in the server's
/// instructions, and the tools that it concerns repeat the part that applies to them, so an agent
/// never claims more than the records hold.
pub const LIMITS: &str = "What the runtime records: one journal row per step, sleep, wait or inbox value, written when a try ends. \
A step that is running right now has no row until its try finishes, so the newest entry may not be what is executing. \
There is no per-attempt history: a step keeps its try count and its last error only, earlier tries' errors and times are gone, \
and a try cut short by a killed worker isn't counted. Purged runs have no input, output or entry outputs. \
Wait tokens and resume values are deleted when a run ends. The graph is the observed order of entries, not the workflow's declared control flow. \
Payloads pass through Spinto's payload policy (secret-looking keys and values redacted, or payloads hidden), and hidden context values are never returned.";

const INSTRUCTIONS: &str = "Spinto reads a Laravel for Rust application's durable workflow runs: their status, journal entries, waits, failures and attributes, \
the same records the Spinto dashboard shows. Every tool is read-only; nothing here can retry, cancel or resume a run. \
Start with spinto_overview or spinto_search, list with spinto_list_runs / spinto_list_failures / spinto_list_waiting, then fetch one run with spinto_get_run. \
Every result carries `contractVersion` and `provenance` (the store, table and row it was read from, and when).";

const CAPABILITIES: &str = "What this Spinto install can read: the workflow store and its tables, whether runs can be listed, \
whether step outputs are recorded, the attempt-history model (`tryCountAndLastError`: a try count and the last error per step, no per-attempt history), \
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
Add `payloads` to `include` for the redacted input, output and entry outputs, `timeline` for timestamped events, and `graph` for the observed execution graph. \
A step that is running right now has no journal row yet. Each step keeps its try count and last error only, not a history of attempts. \
Purged runs have no payloads.";

const GET_ENTRY: &str = "Fetches one journal entry of a run, by its ID (`kind:name`, such as `step:provision workspace`) or its index: \
status, tries, scheduled wake time, redacted output, last error, the wait it belongs to, and its timeline events. \
The runtime keeps one row per entry and overwrites it on each try, so earlier tries' errors and times aren't available, \
and a step that is running right now has no entry until its try ends.";

const LIST_FAILURES: &str = "Lists the runs on the dashboard's Failures page, newest first, with each run's redacted error and the entry it stopped at. \
Same filters and paging as spinto_list_runs. A step that failed and will be tried again belongs to a run that is still waiting \
(activity `retryScheduled`, see spinto_list_waiting). The error is the last try's: earlier tries' errors aren't recorded.";

const LIST_WAITING: &str = "Lists the runs on the dashboard's Waiting page, newest first: runs sleeping, awaiting a resume (with the tokens they wait for), \
or waiting out a retry backoff, each with `wakeAt`, when the runtime will advance it on its own. \
Same filters and paging as spinto_list_runs. Spinto can't resume a run; the application does that with `laravel::workflow::resume`.";

const LIST_WORKFLOWS: &str = "Lists the workflow names seen in the store, with run counts by status, first and last seen, \
and the entry names their runs reached, in first-reached order. Observed entries are what runs actually reached, not the workflow's declared steps.";

const SEARCH: &str = "Keyword search across run IDs (prefix), workflow names, attribute values, journal entry names and redacted error text. \
Case-insensitive substring match, not semantic search, and payloads are never searched. Bounded: it reads the workflow list, \
the store's own run-ID and attribute search, the newest run summaries and the full journals of the newest runs; \
`scanned` says exactly how much it read and `complete` whether that covered every run.";

/// Where a tool's reads run. The workflow reader uses the application's helpers, which need the
/// application context, and the SDK runs each request on a task of its own, so every tool call
/// enters a context explicitly.
#[derive(Clone)]
enum Scope {
    /// The stdio command: each call gets a fresh context, the way each HTTP request does.
    Application(Application),
    /// The HTTP endpoint: the request's own context.
    Request(Context),
}

impl Scope {
    async fn run<T>(&self, work: impl Future<Output = T> + Send) -> T {
        match self {
            Self::Application(app) => app.scope(async move || work.await).await,
            Self::Request(context) => context.clone().scope(work).await,
        }
    }
}

/// Spinto's MCP server: read-only tools over the workflow store, through [`Reader`].
#[derive(Clone)]
pub struct SpintoMcp {
    scope: Scope,
}

impl SpintoMcp {
    /// A server whose tool calls each run in a fresh context of `app`, for the stdio command.
    #[must_use]
    pub fn for_application(app: Application) -> Self {
        Self {
            scope: Scope::Application(app),
        }
    }

    /// A server whose tool calls run in `context`, such as the context of the HTTP request that
    /// carries them.
    #[must_use]
    pub fn for_context(context: Context) -> Self {
        Self {
            scope: Scope::Request(context),
        }
    }

    /// Runs `work` in the application context and turns its outcome into a tool result. A failed
    /// read is a tool error the agent can see, never a protocol error.
    async fn answer(
        &self,
        tool: &'static str,
        work: impl Future<Output = laravel::Result<Answer>> + Send,
    ) -> CallToolResult {
        match self.scope.run(work).await {
            Ok(answer) => answer.into_result(tool),
            Err(error) => {
                tracing::warn!(tool, error = %error, "a Spinto MCP tool couldn't read the workflow store");

                let (kind, message) = refusal(&error);
                failure(tool, kind, message)
            }
        }
    }
}

/// What a tool tells the agent when the reader refuses: a kind to branch on and a message that
/// says what to do next. Any other error, such as a database driver's, stays in the
/// application's log rather than going over the wire.
fn refusal(error: &laravel::Error) -> (&'static str, String) {
    let Some(refusal) = error.downcast_ref::<ReaderError>() else {
        return (
            "storeError",
            "Spinto couldn't read the workflow store. The application's log has the error."
                .to_owned(),
        );
    };

    match refusal {
        ReaderError::ListingUnsupported { store, driver } => (
            "unsupported",
            format!(
                "Listing, counting and searching runs needs the database workflow store, and the \
                 default store `{store}` uses the `{driver}` driver. spinto_get_run and \
                 spinto_get_entry still read one run by its ID through the runtime."
            ),
        ),
        ReaderError::StoreMissing { store } => (
            "storeMissing",
            format!(
                "The default workflow store `{store}` isn't defined in the application's \
                 `config.workflow`. Check WORKFLOW_STORE."
            ),
        ),
        ReaderError::Schema { missing } => (
            "schemaMismatch",
            format!(
                "The workflow tables lack columns Spinto reads: {}. Run the application's \
                 migrations, or check that this Spinto release supports the application's \
                 Laravel for Rust version.",
                missing.join(", ")
            ),
        ),
        ReaderError::InvalidFilter(message) => ("invalidArgument", format!("{message}.")),
    }
}

/// A tool's successful outcome: its record, where the record came from, and a concise text.
pub(super) struct Answer {
    pub provenance: Provenance,
    pub result: Value,
    pub text: String,
    /// An answer the agent should treat as a tool error, such as a run that doesn't exist.
    pub not_found: bool,
}

impl Answer {
    pub fn new(
        provenance: Provenance,
        result: impl Serialize,
        text: String,
    ) -> laravel::Result<Self> {
        Ok(Self {
            provenance,
            result: serde_json::to_value(result)?,
            text,
            not_found: false,
        })
    }

    fn into_result(self, tool: &str) -> CallToolResult {
        let mut structured = json!({
            "contractVersion": CONTRACT_VERSION,
            "tool": tool,
            "provenance": self.provenance,
            "result": self.result,
        });

        // Every error result has an `error.kind`, so an agent checks one field.
        if self.not_found {
            structured["error"] = json!({ "kind": "notFound", "message": self.text });
        }

        // The JSON goes in a second text block too, as the specification recommends for clients
        // that read only `content`.
        let content = vec![
            ContentBlock::text(self.text),
            ContentBlock::text(structured.to_string()),
        ];
        let mut result = if self.not_found {
            CallToolResult::error(content)
        } else {
            CallToolResult::success(content)
        };
        result.structured_content = Some(structured);

        result
    }
}

fn failure(tool: &str, kind: &str, message: String) -> CallToolResult {
    let structured = json!({
        "contractVersion": CONTRACT_VERSION,
        "tool": tool,
        "error": { "kind": kind, "message": message },
    });
    let mut result = CallToolResult::error(vec![ContentBlock::text(message)]);
    result.structured_content = Some(structured);

    result
}

/// Where the store's records come from, for results that aren't one row: lists, counts, searches.
pub(super) fn store_provenance(source: Source, key: Option<String>) -> Provenance {
    let config = laravel::config();
    let store = config.workflow.default.clone();
    let (connection, table) = match config.workflow.stores.get(&store) {
        Some(StoreConfig::Database(database)) => (
            database.connection.clone(),
            Some(database.runs_table.clone()),
        ),
        _ => (None, None),
    };

    Provenance {
        source,
        store,
        connection,
        table,
        key,
        read_at: laravel::now().timestamp(),
    }
}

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
    const fn as_str(self) -> &'static str {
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

/// A part of a run that `spinto_get_run` can add to its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(crate = "rmcp::schemars", inline)]
pub enum Include {
    Entries,
    Timeline,
    Graph,
    Payloads,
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
const MAX_ID: usize = 128;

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

fn run_id(tool: &str, id: &str) -> Result<String, CallToolResult> {
    let id = id.trim();

    if id.is_empty() || id.len() > MAX_ID {
        return Err(failure(
            tool,
            "invalidArgument",
            "`run_id` must be a run's ID.".into(),
        ));
    }

    Ok(id.to_owned())
}

#[tool_router]
impl SpintoMcp {
    #[tool(
        name = "spinto_capabilities",
        description = CAPABILITIES,
        annotations(title = "Spinto capabilities", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn capabilities(&self) -> CallToolResult {
        self.answer("spinto_capabilities", async {
            let capabilities = Reader::new().capabilities().await?;
            let text = text::capabilities(&capabilities);

            Answer::new(store_provenance(Source::Derived, None), capabilities, text)
        })
        .await
    }

    #[tool(
        name = "spinto_overview",
        description = OVERVIEW,
        annotations(title = "Workflow overview", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn overview(&self, Parameters(params): Parameters<OverviewParams>) -> CallToolResult {
        let range = params.range.unwrap_or(Range::Day);

        self.answer("spinto_overview", async move {
            let overview = Reader::new().overview(range.as_str()).await?;
            let text = text::overview(&overview);

            Answer::new(store_provenance(Source::Derived, None), overview, text)
        })
        .await
    }

    #[tool(
        name = "spinto_list_runs",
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

        self.answer("spinto_list_runs", async move {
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
        name = "spinto_list_failures",
        description = LIST_FAILURES,
        annotations(title = "List failed runs", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn list_failures(
        &self,
        Parameters(params): Parameters<FilteredListParams>,
    ) -> CallToolResult {
        let filters = filters(None, params);

        self.answer("spinto_list_failures", async move {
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
        name = "spinto_list_waiting",
        description = LIST_WAITING,
        annotations(title = "List waiting runs", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn list_waiting(
        &self,
        Parameters(params): Parameters<FilteredListParams>,
    ) -> CallToolResult {
        let filters = filters(None, params);

        self.answer("spinto_list_waiting", async move {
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
        name = "spinto_list_workflows",
        description = LIST_WORKFLOWS,
        annotations(title = "List workflows", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn list_workflows(&self) -> CallToolResult {
        self.answer("spinto_list_workflows", async {
            let definitions = Reader::new().definitions().await?;
            let text = text::workflows(&definitions);

            Answer::new(
                store_provenance(Source::WorkflowStore, None),
                definitions,
                text,
            )
        })
        .await
    }

    #[tool(
        name = "spinto_get_run",
        description = GET_RUN,
        annotations(title = "Get a run", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn get_run(&self, Parameters(params): Parameters<GetRunParams>) -> CallToolResult {
        let id = match run_id("spinto_get_run", &params.run_id) {
            Ok(id) => id,
            Err(invalid) => return invalid,
        };
        let include = params.include.unwrap_or_else(|| vec![Include::Entries]);

        self.answer("spinto_get_run", async move {
            let Some(detail) = Reader::new().run(&id).await? else {
                return not_found(&id);
            };
            let text = text::run(&detail, &include);
            let provenance = detail.run.provenance.clone();

            Answer::new(provenance, shape_run(&detail, &include)?, text)
        })
        .await
    }

    #[tool(
        name = "spinto_get_entry",
        description = GET_ENTRY,
        annotations(title = "Get a journal entry", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn get_entry(&self, Parameters(params): Parameters<GetEntryParams>) -> CallToolResult {
        let id = match run_id("spinto_get_entry", &params.run_id) {
            Ok(id) => id,
            Err(invalid) => return invalid,
        };
        let wanted = params.entry_id.trim().to_owned();

        self.answer("spinto_get_entry", async move {
            let Some(detail) = Reader::new().run(&id).await? else {
                return not_found(&id);
            };
            let entry = detail
                .entries
                .iter()
                .find(|entry| entry.id == wanted || wanted.parse::<u32>().is_ok_and(|index| entry.index == index));

            let Some(entry) = entry else {
                let known: Vec<&str> = detail.entries.iter().map(|entry| entry.id.as_str()).collect();
                let text = format!(
                    "Run {id} has no journal entry `{wanted}`. Its entries are: {}. A step that is running right now has no entry until its try ends.",
                    if known.is_empty() { "none yet".to_owned() } else { known.join(", ") },
                );
                let mut answer = Answer::new(detail.run.provenance.clone(), json!({ "runId": id, "entryId": wanted, "entries": known }), text)?;
                answer.not_found = true;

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
        name = "spinto_search",
        description = SEARCH,
        annotations(title = "Search runs", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn search(&self, Parameters(params): Parameters<SearchParams>) -> CallToolResult {
        let query = params.query.trim().to_owned();

        if query.chars().count() < 2 || query.len() > 200 {
            return failure(
                "spinto_search",
                "invalidArgument",
                "`query` must be 2 to 200 characters.".into(),
            );
        }

        let limit = params
            .limit
            .unwrap_or(search::DEFAULT_LIMIT)
            .clamp(1, search::MAX_LIMIT) as usize;

        self.answer("spinto_search", async move {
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

/// The run as `spinto_get_run` returns it: the full record, less the parts the caller didn't ask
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

const RUN_URI: &str = "spinto://runs/";

#[tool_handler]
impl ServerHandler for SpintoMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .build(),
        )
        .with_server_info(
            Implementation::new("spinto", env!("CARGO_PKG_VERSION"))
                .with_title("Spinto")
                .with_description("Read-only access to Laravel for Rust durable workflow runs."),
        )
        .with_instructions(format!("{INSTRUCTIONS}\n\n{LIMITS}"))
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        let filters = RunFilters {
            range: Some("all".into()),
            per_page: Some(DEFAULT_PAGE),
            ..RunFilters::default()
        };
        let page = self
            .scope
            .run(async move { Reader::new().runs(&filters).await })
            .await
            .map_err(|error| {
                ErrorData::internal_error(
                    format!("Spinto couldn't read the workflow store: {error}"),
                    None,
                )
            })?;

        let resources = page
            .items
            .iter()
            .map(|run| {
                Resource::new(
                    format!("{RUN_URI}{}", run.id),
                    format!("{} {}", run.workflow, run.id),
                )
                .with_description(format!(
                    "A {} run of {}, as Spinto reads it.",
                    run.status_raw, run.workflow
                ))
                .with_mime_type("application/json")
            })
            .collect();

        Ok(cacheable(
            ListResourcesResult::with_all_items(resources),
            &context,
        ))
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, ErrorData> {
        let template = ResourceTemplate::new(format!("{RUN_URI}{{run_id}}"), "run")
            .with_description(
                "One workflow run with its journal, waits and evidence, payloads redacted.",
            )
            .with_mime_type("application/json");

        let result = ListResourceTemplatesResult::with_all_items(vec![template]);

        Ok(if supports_cache_hints(&context) {
            result.with_ttl_ms(0).with_cache_scope(CacheScope::Public)
        } else {
            result
        })
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        let Some(id) = request
            .uri
            .strip_prefix(RUN_URI)
            .filter(|id| !id.is_empty() && id.len() <= MAX_ID)
        else {
            return Err(ErrorData::invalid_params(
                format!("Spinto serves `{RUN_URI}{{run_id}}` resources only."),
                Some(json!({ "uri": request.uri })),
            ));
        };
        let id = id.to_owned();

        let read = self
            .scope
            .run(async move {
                let Some(detail) = Reader::new().run(&id).await? else {
                    return Ok(None);
                };
                let provenance = detail.run.provenance.clone();

                Ok::<_, laravel::Error>(Some(json!({
                    "contractVersion": CONTRACT_VERSION,
                    "provenance": provenance,
                    "result": detail,
                })))
            })
            .await
            .map_err(|error| {
                ErrorData::internal_error(
                    format!("Spinto couldn't read the workflow store: {error}"),
                    None,
                )
            })?;

        let Some(document) = read else {
            return Err(ErrorData::invalid_params(
                "No run with this ID is in the workflow store.",
                Some(json!({ "uri": request.uri })),
            ));
        };

        let contents = ResourceContents::text(document.to_string(), request.uri)
            .with_mime_type("application/json");

        Ok(cacheable(ReadResourceResult::new(vec![contents]), &context).into())
    }
}

fn supports_cache_hints(context: &RequestContext<RoleServer>) -> bool {
    context
        .protocol_version()
        .is_some_and(|version| version >= ProtocolVersion::V_2026_07_28)
}

/// Run records change as runs advance, so they are never fresh for long, and they depend on who
/// may read them.
trait Cacheable: Sized {
    fn with_hints(self) -> Self;
}

impl Cacheable for ListResourcesResult {
    fn with_hints(self) -> Self {
        self.with_ttl_ms(0).with_cache_scope(CacheScope::Private)
    }
}

impl Cacheable for ReadResourceResult {
    fn with_hints(self) -> Self {
        self.with_ttl_ms(0).with_cache_scope(CacheScope::Private)
    }
}

fn cacheable<T: Cacheable>(result: T, context: &RequestContext<RoleServer>) -> T {
    if supports_cache_hints(context) {
        result.with_hints()
    } else {
        result
    }
}

#[cfg(test)]
mod tests {
    use laravel::http::StatusCode;

    use super::refusal;
    use crate::workflows::ReaderError;

    #[test]
    fn each_reader_refusal_has_a_kind_and_a_next_step() {
        let refused =
            |error: ReaderError| refusal(&laravel::Error::new(StatusCode::BAD_REQUEST, error));

        let (kind, message) = refused(ReaderError::ListingUnsupported {
            store: "memory".into(),
            driver: "memory".into(),
        });
        assert_eq!(kind, "unsupported");
        assert!(message.contains("spinto_get_run"));

        let (kind, message) = refused(ReaderError::StoreMissing {
            store: "archive".into(),
        });
        assert_eq!(kind, "storeMissing");
        assert!(message.contains("`archive`") && message.contains("WORKFLOW_STORE"));

        let (kind, message) = refused(ReaderError::Schema {
            missing: vec!["workflow_steps.wake_at".into()],
        });
        assert_eq!(kind, "schemaMismatch");
        assert!(message.contains("workflow_steps.wake_at"));

        let (kind, message) = refused(ReaderError::InvalidFilter(
            "the range `2d` isn't one of 1h, 24h, 7d, 30d or all".into(),
        ));
        assert_eq!(kind, "invalidArgument");
        assert!(message.starts_with("the range `2d`"));
    }

    #[test]
    fn other_errors_stay_in_the_log() {
        let driver = laravel::Error::msg(
            "password authentication failed for user \"spinto\" at db.internal",
        );
        let (kind, message) = refusal(&driver);

        assert_eq!(kind, "storeError");
        assert!(!message.contains("db.internal"));
    }

    #[test]
    fn the_default_answer_leaves_payloads_out_and_says_so() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/run-detail.failed.json"
        );
        let detail: crate::contracts::RunDetail =
            serde_json::from_str(&std::fs::read_to_string(path).expect("the fixture exists"))
                .expect("a run detail");

        let shaped = super::shape_run(&detail, &[super::Include::Entries]).expect("shapes");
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
            super::Include::Entries,
            super::Include::Payloads,
            super::Include::Timeline,
            super::Include::Graph,
        ];
        let shaped = super::shape_run(&detail, &everything).expect("shapes");
        assert_eq!(shaped["omitted"], serde_json::json!([]));
        assert_eq!(
            shaped["input"],
            serde_json::to_value(&detail.input).expect("serializes")
        );
    }
}
