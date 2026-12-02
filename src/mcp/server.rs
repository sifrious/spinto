use std::future::Future;

use laravel::Application;
use laravel::config::workflow::StoreConfig;
use laravel::context::Context;
use rmcp::model::{
    CacheScope, CallToolResult, ContentBlock, Implementation, ListResourceTemplatesResult,
    ListResourcesResult, PaginatedRequestParams, ProtocolVersion, ReadResourceRequestParams,
    ReadResourceResponse, ReadResourceResult, Resource, ResourceContents, ResourceTemplate,
    ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, tool_handler};
use serde::Serialize;
use serde_json::{Value, json};

use crate::contracts::evidence::ReadBound;
use crate::contracts::{CONTRACT_VERSION, Provenance, RunFilters, Source};
use crate::mcp::tools::{Include, whole_run};
use crate::workflows::{Reader, ReaderError};

/// What the workflow runtime records and what it doesn't. Every agent reads this in the server's
/// instructions, and the tools that it concerns repeat the part that applies to them, so an agent
/// never claims more than the records hold.
pub const LIMITS: &str = "What the runtime records: one journal row per step, sleep, wait or inbox value, written when a try ends. \
A step that is running right now has no row until its try finishes, so the newest entry may not be what is executing. \
The store keeps a step's try count and its last error only, and doesn't count a try cut short by a stopped worker. \
Spinto's observer, in workers that run it, records each try as it starts and ends, a cut-short try included: an entry's `attempts` give each try's `source`, \
and the run's `observations` evidence check says what was merged. Runs from before the observer ran, or older than its retention, have only the store's record. Purged runs have no input, output or entry outputs. \
Wait tokens and resume values are deleted when a run ends. The graph is the observed order of entries, not the workflow's declared control flow. \
Payloads pass through Spinto's payload policy (secret-looking keys and values redacted, or payloads hidden), and hidden context values are never returned.";

const INSTRUCTIONS: &str = "Spinto reads a Laravel for Rust application's durable workflow runs (their status, journal entries, waits, failures and attributes) and its queues, failed jobs and batches, \
the same records the Spinto dashboard shows. Every tool is read-only; nothing here can retry, cancel or resume a run. \
Start with get_workflow_overview or search_workflows, list with list_workflow_runs / list_workflow_failures / list_waiting_workflows, \
then open one run with inspect_workflow_run and one of its steps with inspect_workflow_step. \
For queued jobs, list_queues shows each queue's depth, list_failed_jobs the failed jobs, and inspect_batch one batch and its jobs. \
Every result carries `contractVersion` and `provenance` (the store, table and row it was read from, and when). \
Spinto shows the application's view of a run. Deployments, server logs and scaling belong to the hosting platform's own tools.";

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
    pub(crate) async fn answer(
        &self,
        tool: &'static str,
        work: impl Future<Output = laravel::Result<Answer>> + Send,
    ) -> CallToolResult {
        match self.scope.run(work).await {
            Ok(answer) => answer.into_result(tool),
            Err(error) => {
                tracing::warn!(tool, error = %error, "a Spinto MCP tool couldn't read the application's records");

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
    if let Some(unreadable) = error.downcast_ref::<crate::observations::Unreadable>() {
        return ("observationsUnavailable", format!("{unreadable}."));
    }
    let Some(refusal) = error.downcast_ref::<ReaderError>() else {
        return (
            "storeError",
            "Spinto couldn't read the application's records. The application's log has the error."
                .to_owned(),
        );
    };

    match refusal {
        ReaderError::ListingUnsupported { store, driver } => (
            "unsupported",
            format!(
                "Listing, counting and searching runs needs the database workflow store, and the \
                 default store `{store}` uses the `{driver}` driver. inspect_workflow_run and \
                 inspect_workflow_step still read one run by its ID through the runtime."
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
pub(crate) struct Answer {
    pub provenance: Provenance,
    pub result: Value,
    /// What a limit cut, for a result that has no place of its own to say it.
    pub bounds: Vec<ReadBound>,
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
            bounds: Vec::new(),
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

        if !self.bounds.is_empty() {
            structured["bounds"] = json!(self.bounds);
        }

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

pub(crate) fn failure(tool: &str, kind: &str, message: String) -> CallToolResult {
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
pub(crate) fn store_provenance(source: Source, key: Option<String>) -> Provenance {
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

/// The longest run ID any tool or resource accepts.
pub(crate) const MAX_ID: usize = 128;

/// How many runs a page of `resources/list` has, newest first.
const RESOURCE_PAGE: u32 = 20;

const RUN_URI: &str = "spinto://runs/";

#[tool_handler(router = super::tools::registry())]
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
                .with_description("Read-only access to Laravel for Rust durable workflow runs, queues, failed jobs and batches."),
        )
        .with_instructions(format!("{INSTRUCTIONS}\n\n{LIMITS}"))
    }

    async fn list_resources(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        let filters = RunFilters {
            range: Some("all".into()),
            cursor: request.and_then(|request| request.cursor),
            per_page: Some(RESOURCE_PAGE),
            ..RunFilters::default()
        };
        let page = self
            .scope
            .run(async move { Reader::new().runs(&filters).await })
            .await
            .map_err(|error| match error.downcast_ref::<ReaderError>() {
                Some(ReaderError::InvalidFilter(why)) => {
                    ErrorData::invalid_params(why.clone(), None)
                }
                _ => ErrorData::internal_error(
                    format!("Spinto couldn't read the workflow store: {error}"),
                    None,
                ),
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

        let mut result = ListResourcesResult::with_all_items(resources);
        result.next_cursor = page.next_cursor;

        Ok(cacheable(result, &context))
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
                Ok::<_, laravel::Error>(whole_run(&id, &Include::ALL).await?.map(
                    |(detail, result)| {
                        json!({
                            "contractVersion": CONTRACT_VERSION,
                            "provenance": detail.run.provenance,
                            "result": result,
                        })
                    },
                ))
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
        assert!(message.contains("inspect_workflow_run"));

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
}
