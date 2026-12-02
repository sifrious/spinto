//! Report exports (SPEC R80–R83): one run, a filtered list of runs, failures or waiting runs, the
//! queues with their failed jobs and batches, and the environment.
//!
//! `GET {path}/reports/run/{run}` and `GET {path}/reports/{runs|failures|waiting|queues|environment}`
//! read through the readers the pages use, behind the same gate, and answer with the report as a
//! printable Inertia page (`Reports/*`), or with `?format=json` as a JSON download. Both carry the
//! same report. The query string takes the page's own filters, `sections` (a comma-separated list
//! of section keys) and `rows` (how many runs, failed jobs or batches a list reads, at most 1,000).

use laravel::http::{Download, IntoResponse, Query, Response, StatusCode};
use laravel::inertia::{self, props};
use laravel::routing::Params;
use laravel::time::Timestamp;
use serde_json::json;

use super::list::{self, ListQuery, RANGES, ReadError};
use super::{failures, queues, runs, waiting};
use crate::contracts::exports::{Report, ReportFilter, ReportKind, ReportRecords};
use crate::contracts::queues::{BatchFilters, FailedJobFilters, FailedJobs};
use crate::contracts::{
    CONTRACT_VERSION, Known, Paginated, Provenance, RunFilters, RunSummary, Source,
};
use crate::exports::{self, Choice, PAYLOADS};
use crate::queues::{MAX_PER_PAGE, Queues};
use crate::workflows::redaction::PayloadMode;
use crate::workflows::{PayloadPolicy, Reader};

/// An export's query string. Lenient, as the pages' are: unknown and blank values are ignored.
#[laravel::query]
pub struct ExportQuery {
    /// `json` for the download; anything else is the printable page.
    pub format: Option<String>,
    pub sections: Option<String>,
    pub rows: Option<u32>,
    pub status: Option<String>,
    pub workflow: Option<String>,
    pub search: Option<String>,
    pub attribute: Option<String>,
    pub range: Option<String>,
    pub connection: Option<String>,
    pub queue: Option<String>,
}

/// What every report shares: the read time, the payload policy and the base path.
struct Context {
    now: Timestamp,
    policy: PayloadPolicy,
    base: String,
}

impl Context {
    fn new() -> Self {
        let (settings, base) = list::settings();

        Self {
            now: laravel::now().timestamp(),
            policy: PayloadPolicy::from_config(&settings),
            base,
        }
    }

    fn payloads_allowed(&self) -> bool {
        self.policy.mode == PayloadMode::Redacted
    }

    fn report(
        &self,
        kind: ReportKind,
        title: String,
        filters: Vec<ReportFilter>,
        choice: Choice,
        records: ReportRecords,
    ) -> Report {
        Report {
            contract_version: CONTRACT_VERSION.into(),
            kind,
            title,
            application: laravel::config().app.name.clone(),
            read_at: self.now,
            filters,
            sections: choice.included,
            omitted: choice.omitted,
            payloads: self.policy.describe(),
            provenance: exports::sources(&records, self.now),
            records,
        }
    }
}

/// One run's report.
pub async fn run(
    Params(run): Params<String>,
    Query(query): Query<ExportQuery>,
) -> laravel::Result<Response> {
    let context = Context::new();
    let reader = Reader::at(context.now);
    let detail = match reader.run(&run).await {
        Ok(Some(detail)) => crate::checks::checked(detail).await?,
        Ok(None) => return Err(laravel::abort_with(404, "Spinto has no run with this ID.")),
        Err(error) => return Err(refused("the run", &error)),
    };
    let mut choice = exports::choose(
        ReportKind::Run,
        query.sections.as_deref(),
        context.payloads_allowed(),
    );
    let payloads = choice.includes(PAYLOADS);

    let mut records = ReportRecords {
        run: Some(detail.run.clone()),
        error: Some(detail.error),
        context_keys: Some(detail.context_keys),
        ..ReportRecords::default()
    };
    if choice.includes("graph") {
        records.graph = Some(detail.graph);
    }
    if choice.includes("timeline") {
        records.timeline = Some(detail.timeline);
    }
    if ["graph", "timeline", "entries"]
        .iter()
        .any(|key| choice.includes(key))
    {
        let mut entries = detail.entries;
        if !payloads {
            exports::without_outputs(&mut entries);
        }
        records.entries = Some(entries);
    }
    if choice.includes("waits") {
        records.waits = Some(detail.waits);
    }
    if choice.includes("checks") {
        records.evidence = Some(detail.evidence);
    }
    if choice.includes("attempts") {
        match reader.attempt_tree(&detail.run.id).await {
            Ok(tree) => records.attempt_tree = tree,
            Err(error) => choice.leave_out("attempts", observations_reason(&error)),
        }
    }
    if payloads {
        records.input = Some(detail.input);
        records.output = Some(detail.output);
    }

    let title = format!("{} run", detail.run.workflow);
    let report = context.report(ReportKind::Run, title, Vec::new(), choice, records);

    respond(
        report,
        &query,
        Some(&detail.run.id),
        "Reports/Run",
        json!({}),
    )
}

/// The report of a list page, the queues or the environment.
pub async fn report(
    Params(kind): Params<String>,
    Query(query): Query<ExportQuery>,
) -> laravel::Result<Response> {
    match kind.as_str() {
        "runs" => run_list(ReportKind::Runs, query).await,
        "failures" => run_list(ReportKind::Failures, query).await,
        "waiting" => run_list(ReportKind::Waiting, query).await,
        "queues" => queue_report(query).await,
        "environment" => environment(query).await,
        _ => Err(laravel::abort_with(
            404,
            "Spinto has no report by that name.",
        )),
    }
}

async fn run_list(kind: ReportKind, query: ExportQuery) -> laravel::Result<Response> {
    let context = Context::new();
    let reader = Reader::at(context.now);
    let rows = exports::rows(query.rows);
    let filters = ListQuery {
        status: query.status.clone(),
        workflow: query.workflow.clone(),
        search: query.search.clone(),
        attribute: query.attribute.clone(),
        range: query.range.clone(),
        cursor: None,
        per_page: None,
    }
    .filters();
    let mut choice = exports::choose(kind, query.sections.as_deref(), context.payloads_allowed());
    let (title, what, table) = match kind {
        ReportKind::Failures => (
            "Failed runs",
            "failed runs",
            failures::table(&context.base, Vec::new()),
        ),
        ReportKind::Waiting => (
            "Waiting runs",
            "waiting runs",
            waiting::table(&context.base, Vec::new()),
        ),
        _ => ("Runs", "runs", runs::table(&context.base, Vec::new())),
    };

    let mut records = ReportRecords::default();
    if choice.includes("summary") || choice.includes("runs") {
        match list_runs(&reader, kind, &filters, rows).await {
            Ok(page) => {
                if choice.includes("summary") {
                    records.summary = Some(exports::run_counts(&page.items));
                }
                if choice.includes("runs") {
                    records.runs = Some(page);
                }
            }
            Err(error) => {
                let reason = reason(&ReadError::new(what, &error));
                choice.leave_out("summary", reason.clone());
                choice.leave_out("runs", reason);
            }
        }
    }

    let applied = run_filters(&filters, rows);
    let report = context.report(kind, title.into(), applied, choice, records);

    respond(
        report,
        &query,
        None,
        "Reports/Runs",
        json!({ "runs": table }),
    )
}

/// Up to `rows` runs, newest first, through the page's own read, one page at a time.
async fn list_runs(
    reader: &Reader,
    kind: ReportKind,
    filters: &RunFilters,
    rows: u32,
) -> laravel::Result<Paginated<RunSummary>> {
    let read = async |cursor: Option<String>, size: u32| {
        let filters = RunFilters {
            cursor,
            per_page: Some(size),
            ..filters.clone()
        };

        match kind {
            ReportKind::Failures => reader.failures(&filters).await,
            ReportKind::Waiting => reader.waiting(&filters).await,
            _ => reader.runs(&filters).await,
        }
    };

    let mut page = read(None, rows.min(MAX_PER_PAGE)).await?;
    while let Some(cursor) = page.next_cursor.clone()
        && (page.items.len() as u32) < rows
    {
        let next = read(
            Some(cursor),
            (rows - page.items.len() as u32).min(MAX_PER_PAGE),
        )
        .await?;
        exports::append(&mut page, next);
    }
    page.per_page = rows;

    Ok(page)
}

async fn queue_report(query: ExportQuery) -> laravel::Result<Response> {
    let context = Context::new();
    let reader = Queues::at(context.now);
    let rows = exports::rows(query.rows);
    let filters = FailedJobFilters {
        connection: text(query.connection.clone()),
        queue: text(query.queue.clone()),
        cursor: None,
        per_page: None,
    };
    let mut choice = exports::choose(
        ReportKind::Queues,
        query.sections.as_deref(),
        context.payloads_allowed(),
    );
    if !choice.includes("failedJobs") {
        choice.leave_out(
            PAYLOADS,
            "Only failed jobs carry payloads, and this export leaves them out.",
        );
    }

    let mut records = ReportRecords::default();
    if choice.includes("queues") {
        records.queues = Some(reader.depths().await);
    }
    if choice.includes("failedJobs") {
        match failed_jobs(&reader, &filters, rows).await {
            Ok(mut failed) => {
                if !choice.includes(PAYLOADS) {
                    exports::without_job_payloads(&mut failed);
                }
                records.failed_jobs = Some(failed);
            }
            Err(error) => {
                choice.leave_out(
                    "failedJobs",
                    reason(&ReadError::queue("failed jobs", &error)),
                );
                choice.leave_out(PAYLOADS, "The failed jobs couldn't be read.");
            }
        }
    }
    if choice.includes("batches") {
        match batches(&reader, rows).await {
            Ok(page) => records.batches = Some(page),
            Err(error) => choice.leave_out("batches", reason(&ReadError::queue("batches", &error))),
        }
    }

    let mut applied = Vec::new();
    if let Some(connection) = &filters.connection {
        applied.push(filter("connection", "Connection", connection, connection));
    }
    if let Some(queue) = &filters.queue {
        applied.push(filter("queue", "Queue", queue, queue));
    }
    applied.push(rows_filter(rows, "failed jobs and batches"));

    let report = context.report(
        ReportKind::Queues,
        "Queues".into(),
        applied,
        choice,
        records,
    );
    let tables = json!({
        "queues": queues::depth_table(),
        "failedJobs": queues::failed_jobs_table(&context.base, Vec::new()),
        "batches": queues::batches_table(&context.base),
    });

    respond(report, &query, None, "Reports/Queues", tables)
}

/// The failed jobs list as its page reads it, with up to `rows` jobs.
async fn failed_jobs(
    reader: &Queues,
    filters: &FailedJobFilters,
    rows: u32,
) -> laravel::Result<FailedJobs> {
    let read = async |cursor: Option<String>, size: u32| {
        reader
            .failed_jobs(&FailedJobFilters {
                cursor,
                per_page: Some(size),
                ..filters.clone()
            })
            .await
    };

    let mut failed = read(None, rows.min(MAX_PER_PAGE)).await?;
    if let Known::Value { value: page } = &mut failed.page {
        while let Some(cursor) = page.next_cursor.clone()
            && (page.items.len() as u32) < rows
        {
            let next = read(
                Some(cursor),
                (rows - page.items.len() as u32).min(MAX_PER_PAGE),
            )
            .await?;
            match next.page {
                Known::Value { value } => exports::append(page, value),
                _ => break,
            }
        }
        page.per_page = rows;
    }

    Ok(failed)
}

/// Up to `rows` batches, newest first, as the batches page reads them.
async fn batches(
    reader: &Queues,
    rows: u32,
) -> laravel::Result<Paginated<crate::contracts::queues::BatchSummary>> {
    let read = async |cursor: Option<String>, size: u32| {
        reader
            .batches(&BatchFilters {
                cursor,
                per_page: Some(size),
            })
            .await
    };

    let mut page = read(None, rows.min(MAX_PER_PAGE)).await?;
    while let Some(cursor) = page.next_cursor.clone()
        && (page.items.len() as u32) < rows
    {
        let next = read(
            Some(cursor),
            (rows - page.items.len() as u32).min(MAX_PER_PAGE),
        )
        .await?;
        exports::append(&mut page, next);
    }
    page.per_page = rows;

    Ok(page)
}

async fn environment(query: ExportQuery) -> laravel::Result<Response> {
    let context = Context::new();
    let mut choice = exports::choose(
        ReportKind::Environment,
        query.sections.as_deref(),
        context.payloads_allowed(),
    );
    let mut records = ReportRecords::default();
    let mut store = None;

    if choice.includes("capabilities") {
        match Reader::at(context.now).capabilities().await {
            Ok(capabilities) => {
                store = Some(capabilities.store.clone());
                records.capabilities = Some(capabilities);
            }
            Err(error) => choice.leave_out(
                "capabilities",
                reason(&ReadError::new("capabilities", &error)),
            ),
        }
    }

    let mut report = context.report(
        ReportKind::Environment,
        "Environment".into(),
        Vec::new(),
        choice,
        records,
    );
    // Capabilities are worked out from the configuration and the store's tables, not read from rows.
    if let Some(store) = store {
        report.provenance.push(Provenance {
            source: Source::Derived,
            store: store.name,
            connection: store.connection,
            table: None,
            key: None,
            read_at: context.now,
        });
    }

    respond(report, &query, None, "Reports/Environment", json!({}))
}

/// The report as a JSON download, or as its printable page with the tables the page draws it with.
fn respond(
    report: Report,
    query: &ExportQuery,
    subject: Option<&str>,
    component: &str,
    tables: serde_json::Value,
) -> laravel::Result<Response> {
    if query.format.as_deref().map(str::trim) == Some("json") {
        let name = exports::file_name(report.kind, subject, report.read_at);
        let body = serde_json::to_vec_pretty(&report)
            .map_err(|error| laravel::Error::msg(error.to_string()))?;

        return Ok(Download::new(name, body).into_response());
    }

    Ok(inertia::render(
        component,
        props! {
            report => report,
            tables => tables,
        },
    )
    .into_response())
}

/// The filters a list report read its runs with, in the list page's words.
fn run_filters(filters: &RunFilters, rows: u32) -> Vec<ReportFilter> {
    let mut applied = Vec::new();

    if let Some(status) = &filters.status {
        applied.push(filter("status", "Status", status, status));
    }
    if let Some(workflow) = &filters.workflow {
        applied.push(filter("workflow", "Workflow", workflow, workflow));
    }
    if let Some(search) = &filters.search {
        applied.push(filter("search", "Search", search, search));
    }
    if let Some(attribute) = &filters.attribute {
        applied.push(filter("attribute", "Attribute", attribute, attribute));
    }
    let range = filters.range.as_deref().unwrap_or("all");
    let text = RANGES
        .iter()
        .find(|(value, _, _)| *value == range)
        .map_or(range, |(_, _, label)| label);
    applied.push(filter("range", "Created", range, text));
    applied.push(rows_filter(rows, "runs"));

    applied
}

fn rows_filter(rows: u32, noun: &str) -> ReportFilter {
    filter(
        "rows",
        "Rows",
        &rows.to_string(),
        &format!("The newest {rows} {noun}, at most"),
    )
}

fn filter(key: &str, label: &str, value: &str, text: &str) -> ReportFilter {
    ReportFilter {
        key: key.into(),
        label: label.into(),
        value: value.into(),
        text: text.into(),
    }
}

fn reason(error: &ReadError) -> String {
    format!("{}. {}", error.title, error.hint)
}

/// Why the attempt tree couldn't be read, without the driver's text: Spinto's own tables' error
/// says so itself, and any other is the workflow store's.
fn observations_reason(error: &laravel::Error) -> String {
    match error.downcast_ref::<crate::observations::Unreadable>() {
        Some(unreadable) => unreadable.to_string(),
        None => reason(&ReadError::new("the attempt tree", error)),
    }
}

/// A read that failed before there was anything to report: the error page says what failed, in
/// Spinto's words, never the driver's.
fn refused(what: &str, error: &laravel::Error) -> laravel::Error {
    let read = ReadError::new(what, error);
    let status = match error.status() {
        status if status.is_client_error() || status.is_server_error() => status,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    };

    laravel::abort_with(status.as_u16(), read.title)
}

fn text(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}
