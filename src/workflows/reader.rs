use std::collections::BTreeMap;

use laravel::config::workflow::StoreConfig;
use laravel::db::{Builder, Condition, col};
use laravel::http::StatusCode;
use laravel::time::Timestamp;
use laravel::workflow::{RunId, RunInfo};

use super::redaction::{Names, PayloadPolicy};
use super::rows::{JournalCut, RunPayloads, RunRecord, RunRow, Scope, StepRow, Tables};
use super::store::{DatabaseStore, MAX_ENTRIES, MAX_PAGE_ENTRIES};
use super::{derive, facts};
use crate::config::SpintoConfig;
use crate::contracts::evidence::{ObservationAvailability, ReadBound, ReconciliationFact};
use crate::contracts::{
    Activity, CONTRACT_VERSION, Capabilities, CheckOutcome, DurationStats, Entry, EvidenceCheck,
    Known, Overview, Paginated, RunDetail, RunFilters, RunStatus, RunSummary, SchemaCheck, Source,
    StoreInfo, WorkflowDefinition, WorkflowTotals,
};

/// Runs per page when the filters don't say.
pub const DEFAULT_PER_PAGE: u32 = 25;

/// The most runs one page shows.
pub const MAX_PER_PAGE: u32 = 100;

/// `total` counts matching runs up to this many, and says "more than" beyond it.
pub const COUNT_CAP: u64 = 10_000;

/// The overview's duration percentiles read at most this many finished runs.
pub const DURATION_SAMPLE: u64 = 10_000;

/// The overview classifies at most this many waiting runs by what they wait for.
pub const WAITING_SAMPLE: u64 = 5_000;

/// The runs per workflow whose entries `definitions` reads for the observed entry names.
pub const DEFINITION_SAMPLE: u64 = 20;

/// A search matches at most this many distinct attribute name and value pairs that contain it,
/// the first in value order. Runs matched only by later pairs are left out.
pub const SEARCHED_VALUES: u64 = 500;

/// The most groups, a workflow with a status, that the overview counts.
const MAX_GROUPS: u64 = 1_000;

/// The most workflows the workflows page lists.
pub const MAX_WORKFLOWS: u64 = 500;

/// Why the reader couldn't answer, in words a page can show. It travels inside a
/// [`laravel::Error`]; find it with `error.downcast_ref::<ReaderError>()`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReaderError {
    /// The default workflow store isn't a database store, so its runs can't be listed.
    #[error(
        "listing runs needs the database workflow store; the store `{store}` uses the `{driver}` driver, which Spinto can only read one run at a time through `laravel::workflow::find`"
    )]
    ListingUnsupported { store: String, driver: String },
    /// `config.workflow` names a default store it doesn't define.
    #[error("the workflow store `{store}` isn't defined in `config.workflow`")]
    StoreMissing { store: String },
    /// The store's tables are missing columns Spinto reads.
    #[error("the workflow tables are missing what Spinto reads: {}", missing.join(", "))]
    Schema { missing: Vec<String> },
    /// A filter value Spinto doesn't accept.
    #[error("{0}")]
    InvalidFilter(String),
}

impl ReaderError {
    pub(crate) fn into_error(self) -> laravel::Error {
        let status = match &self {
            Self::ListingUnsupported { .. } => StatusCode::NOT_IMPLEMENTED,
            Self::StoreMissing { .. } | Self::Schema { .. } => StatusCode::SERVICE_UNAVAILABLE,
            Self::InvalidFilter(_) => StatusCode::UNPROCESSABLE_ENTITY,
        };

        laravel::Error::new(status, self)
    }
}

/// The application's default workflow store, as Spinto can read it.
enum Store {
    Database(DatabaseStore),
    Other { name: String, driver: String },
}

/// Reads runs from the configured workflow store into `spinto.v1` records. Read-only, always.
///
/// Every method reads `config.workflow` when it runs, so a `Reader` is cheap to make per request.
#[derive(Debug, Clone)]
pub struct Reader {
    pub(crate) now: Option<Timestamp>,
}

impl Reader {
    /// A reader for the application's default workflow store.
    pub fn new() -> Self {
        Self { now: None }
    }

    /// A reader that measures elapsed times and "still in the future" from `now` instead of the
    /// application's clock.
    #[must_use]
    pub fn at(now: Timestamp) -> Self {
        Self { now: Some(now) }
    }

    pub(crate) fn now(&self) -> Timestamp {
        self.now.unwrap_or_else(|| laravel::now().timestamp())
    }

    pub(crate) fn policy() -> PayloadPolicy {
        laravel::config()
            .get::<SpintoConfig>()
            .map_or_else(PayloadPolicy::default, PayloadPolicy::from_config)
    }

    fn store() -> laravel::Result<Store> {
        let config = laravel::config();
        let workflow = &config.workflow;
        let Some(store) = workflow.stores.get(&workflow.default) else {
            return Err(ReaderError::StoreMissing {
                store: workflow.default.clone(),
            }
            .into_error());
        };

        Ok(match store {
            StoreConfig::Database(store) => Store::Database(DatabaseStore {
                name: workflow.default.clone(),
                connection: store.connection.clone(),
                tables: Tables {
                    runs: store.runs_table.clone(),
                    steps: store.steps_table.clone(),
                    waits: store.waits_table.clone(),
                    resumes: store.resumes_table.clone(),
                    attributes: store.attributes_table.clone(),
                },
            }),
            other => Store::Other {
                name: workflow.default.clone(),
                driver: other.driver().to_owned(),
            },
        })
    }

    fn database() -> laravel::Result<DatabaseStore> {
        match Self::store()? {
            Store::Database(store) => Ok(store),
            Store::Other { name, driver } => Err(ReaderError::ListingUnsupported {
                store: name,
                driver,
            }
            .into_error()),
        }
    }

    fn scope(&self, store: &DatabaseStore) -> Scope {
        Scope {
            store: store.name.clone(),
            connection: store.connection.clone(),
            tables: store.tables.clone(),
            read_at: self.now(),
            source: Source::WorkflowStore,
        }
    }

    /// Turn a failed query into a schema error when the store's tables are missing columns.
    async fn diagnose(store: &DatabaseStore, error: laravel::Error) -> laravel::Error {
        let schema = store.schema().await;
        if schema.outcome == CheckOutcome::Fail {
            return ReaderError::Schema {
                missing: schema.missing,
            }
            .into_error();
        }

        error
    }

    /// What the store supports, whether its tables have the columns Spinto reads, and what the
    /// queues can report.
    pub async fn capabilities(&self) -> laravel::Result<Capabilities> {
        let policy = Self::policy();
        let runtime_events = ["RunCompleted", "RunFailed", "RunCancelled"]
            .map(String::from)
            .to_vec();
        let queues = crate::queues::Queues::at(self.now()).capabilities().await;

        Ok(match Self::store()? {
            Store::Database(store) => {
                let schema = store.schema().await;
                let tables = &store.tables;

                Capabilities {
                    contract_version: CONTRACT_VERSION.into(),
                    store: StoreInfo {
                        name: store.name.clone(),
                        driver: "database".into(),
                        connection: store.connection.clone(),
                        tables: BTreeMap::from([
                            ("runs".into(), tables.runs.clone()),
                            ("steps".into(), tables.steps.clone()),
                            ("waits".into(), tables.waits.clone()),
                            ("resumes".into(), tables.resumes.clone()),
                            ("attributes".into(), tables.attributes.clone()),
                        ]),
                    },
                    listing: Known::value(true),
                    step_outputs: Known::value(true),
                    attempt_history: "tryCountAndLastError".into(),
                    runtime_events,
                    read_only: true,
                    schema,
                    payloads: policy.describe(),
                    queues,
                }
            }
            Store::Other { name, driver } => Capabilities {
                contract_version: CONTRACT_VERSION.into(),
                store: StoreInfo {
                    name: name.clone(),
                    driver: driver.clone(),
                    connection: None,
                    tables: BTreeMap::new(),
                },
                listing: Known::unsupported(
                    ReaderError::ListingUnsupported {
                        store: name.clone(),
                        driver: driver.clone(),
                    }
                    .to_string(),
                ),
                step_outputs: Known::unsupported(format!(
                    "the `{driver}` store is read through `laravel::workflow::find`, which doesn't return step outputs"
                )),
                attempt_history: "tryCountAndLastError".into(),
                runtime_events,
                read_only: true,
                schema: SchemaCheck {
                    outcome: CheckOutcome::NotRun,
                    missing: Vec::new(),
                    detail: format!(
                        "The store `{name}` isn't a database store, so it has no tables to check."
                    ),
                },
                payloads: policy.describe(),
                queues,
            },
        })
    }

    /// The overview of runs created within `range` (`1h`, `24h`, `7d`, `30d` or `all`).
    pub async fn overview(&self, range: &str) -> laravel::Result<Overview> {
        let store = Self::database()?;
        match self.overview_from(&store, range).await {
            Ok(overview) => Ok(overview),
            Err(error) if error.is::<ReaderError>() => Err(error),
            Err(error) => Err(Self::diagnose(&store, error).await),
        }
    }

    async fn overview_from(&self, store: &DatabaseStore, range: &str) -> laravel::Result<Overview> {
        let range = if range.trim().is_empty() {
            "24h"
        } else {
            range.trim()
        };
        let now = self.now();
        let since = since(range, now)?;
        let in_range = |query: Builder| match since {
            Some(since) => query.filter(col("created_at").ge(since)),
            None => query,
        };
        let window = match since {
            Some(since) => format!("since {since}"),
            None => "at any time".to_owned(),
        };

        let mut created_by_status: BTreeMap<String, u64> = statuses()
            .into_iter()
            .map(|status| (status.into(), 0))
            .collect();
        let created: Vec<(String, i64)> = in_range(store.runs())
            .select(("status", col("*").count().alias("runs")))
            .group_by(["status"])
            .limit(MAX_GROUPS)
            .get()
            .await?;
        for (status, runs) in created {
            *created_by_status.entry(status).or_default() += u64::try_from(runs).unwrap_or(0);
        }

        let mut active_by_activity: BTreeMap<String, u64> = [
            "queued",
            "running",
            "leaseLapsed",
            "sleeping",
            "awaitingResume",
            "awaitingWorker",
            "retryScheduled",
            "overdue",
            "unknown",
        ]
        .map(|activity| (activity.to_owned(), 0))
        .into_iter()
        .collect();
        active_by_activity.insert(
            "queued".into(),
            store
                .runs()
                .filter(col("status").eq("pending"))
                .count()
                .await?,
        );
        let running = store
            .runs()
            .filter(col("status").eq("running"))
            .count()
            .await?;
        let lease_lapsed = store
            .runs()
            .filter(col("status").eq("running"))
            .filter(col("leased_until").le(now))
            .count()
            .await?;
        active_by_activity.insert("running".into(), running.saturating_sub(lease_lapsed));
        active_by_activity.insert("leaseLapsed".into(), lease_lapsed);
        let waiting_total = store
            .runs()
            .filter(col("status").eq("waiting"))
            .count()
            .await?;
        let mut waiting = store
            .run_rows(
                store
                    .runs()
                    .filter(col("status").eq("waiting"))
                    .order_by(col("id").desc())
                    .limit(WAITING_SAMPLE),
            )
            .await?;
        let ids: Vec<String> = waiting.iter().map(|run| run.id.clone()).collect();
        let mut pending = store.step_heads(&ids, true).await?;
        let resumed = store.resumed_runs(&ids).await?;
        for run in &mut waiting {
            run.resumed = Some(resumed.contains(&run.id));
            run.cut = pending.unread.remove(&run.id);
            let steps = pending
                .steps
                .get(&run.id)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let key = activity_key(derive::activity(run, steps, now));
            *active_by_activity.entry(key.into()).or_default() += 1;
        }
        let unclassified = waiting_total.saturating_sub(waiting.len() as u64);
        *active_by_activity.entry("unknown".into()).or_default() += unclassified;

        let retried_steps = store
            .steps()
            .filter(col("tries").gt(1))
            .when_some(since, |query, since| {
                query.filter(col("started_at").ge(since))
            })
            .count()
            .await?;

        let mut finished: Vec<(Timestamp, Timestamp)> = store
            .runs()
            .filter(col("finished_at").is_not_null())
            .when_some(since, |query, since| {
                query.filter(col("finished_at").ge(since))
            })
            .select(["created_at", "finished_at"])
            .order_by(col("finished_at").desc())
            .limit(DURATION_SAMPLE + 1)
            .get()
            .await?;
        let durations_cut = finished.len() as u64 > DURATION_SAMPLE;
        finished.truncate(DURATION_SAMPLE as usize);
        let durations = duration_stats(
            finished
                .iter()
                .map(|(created_at, finished_at)| derive::duration_ms(*created_at, *finished_at))
                .collect(),
        );

        let mut totals: Vec<(String, String, i64)> = in_range(store.runs())
            .select(("workflow", "status", col("*").count().alias("runs")))
            .group_by(["workflow", "status"])
            .order_by("workflow")
            .limit(MAX_GROUPS + 1)
            .get()
            .await?;
        // The last workflow may have statuses past the limit, so it goes with the ones after it.
        let workflows_cut = totals.len() as u64 > MAX_GROUPS;
        if workflows_cut && let Some((last, _, _)) = totals.pop() {
            totals.retain(|(workflow, _, _)| *workflow != last);
        }
        let mut workflows: Vec<WorkflowTotals> = Vec::new();
        for (workflow, status, runs) in totals {
            if workflows
                .last()
                .is_none_or(|last| last.workflow != workflow)
            {
                workflows.push(WorkflowTotals {
                    workflow: workflow.clone(),
                    by_status: BTreeMap::new(),
                });
            }
            if let Some(last) = workflows.last_mut() {
                *last.by_status.entry(status).or_default() += u64::try_from(runs).unwrap_or(0);
            }
        }

        let range_filter = RunFilters {
            range: Some(range.to_owned()),
            ..RunFilters::default()
        };
        let failures = self
            .page(
                store,
                failures_query(store),
                &RunFilters {
                    per_page: Some(5),
                    ..range_filter.clone()
                },
                false,
            )
            .await?;
        let recent = self
            .page(
                store,
                store.runs(),
                &RunFilters {
                    per_page: Some(10),
                    ..range_filter
                },
                false,
            )
            .await?;

        let mut bounds: Vec<ReadBound> = Vec::new();
        for (id, label, page) in [
            (
                "recentFailures",
                "Journal entries of the recent failures",
                &failures,
            ),
            ("recentRuns", "Journal entries of the recent runs", &recent),
        ] {
            bounds.extend(page.bounds.iter().map(|bound| ReadBound {
                id: id.into(),
                label: label.into(),
                ..bound.clone()
            }));
        }
        let sampled = if durations_cut {
            bounds.push(sampled_durations("finished runs"));
            format!(" Only the {DURATION_SAMPLE} most recently finished runs are measured.")
        } else {
            String::new()
        };
        if unclassified > 0 {
            bounds.push(ReadBound::cut(
                "waitingRuns",
                "Waiting runs by what they wait for",
                WAITING_SAMPLE,
                waiting.len() as u64,
                Known::value(waiting_total),
                format!("The newest {WAITING_SAMPLE} were classified. The other {unclassified} count as unknown."),
            ));
        }
        let unread = waiting.iter().filter(|run| run.cut.is_some()).count();
        if unread > 0 {
            bounds.push(ReadBound::cut(
                "waitingEntries",
                "Pending entries of waiting runs",
                MAX_PAGE_ENTRIES,
                MAX_PAGE_ENTRIES,
                Known::unknown("Spinto didn't add them up"),
                format!("{unread} waiting runs have more pending entries than were left to read, so what they wait for counts as unknown unless the run itself says it."),
            ));
        }
        if workflows_cut {
            bounds.push(ReadBound::cut(
                "workflows",
                "Workflows by status",
                MAX_GROUPS,
                workflows.len() as u64,
                Known::unknown("Spinto didn't count them"),
                "The first by name are listed. The totals by status count every workflow.",
            ));
        }
        let unclassified_note = if unclassified > 0 {
            format!(
                " {unclassified} waiting runs beyond the newest {WAITING_SAMPLE} weren't classified and count as unknown."
            )
        } else {
            String::new()
        };
        let runs = &store.tables.runs;
        let steps = &store.tables.steps;
        let waits = &store.tables.waits;
        let aggregation = vec![
            format!("createdByStatus: runs whose {runs}.created_at is {window}, by {runs}.status."),
            format!(
                "activeByActivity: every unfinished run now, whatever the range. queued counts status pending. running counts status running, except leaseLapsed: running runs whose {runs}.leased_until has passed. Each waiting run counts once: awaitingWorker when a resume delivered its value and no worker has read it ({waits}.resumed_at set), overdue when its {runs}.wake_at has passed, otherwise sleeping, awaitingResume or retryScheduled by its pending journal entry, or unknown when no pending entry says why.{unclassified_note}"
            ),
            format!(
                "retriedSteps: {steps} rows with tries greater than 1 whose started_at is {window}. A step waiting for its second try has tries 1, and a try a crashed worker never reported isn't counted."
            ),
            format!(
                "durations: finished_at minus created_at of the completed, failed and cancelled runs whose {runs}.finished_at is {window}; nearest-rank percentiles.{sampled}"
            ),
            format!(
                "recentFailures: the 5 newest runs created {window} that failed or have a failed entry."
            ),
            format!("recentRuns: the 10 newest runs created {window}."),
            format!("workflows: runs created {window}, by workflow and status."),
        ];

        Ok(Overview {
            range: range.to_owned(),
            since: Known::from_option(since, Known::None),
            created_by_status,
            active_by_activity,
            retried_steps,
            durations,
            recent_failures: failures.items,
            recent_runs: recent.items,
            workflows,
            aggregation,
            bounds,
        })
    }

    /// Runs newest first, filtered.
    pub async fn runs(&self, filters: &RunFilters) -> laravel::Result<Paginated<RunSummary>> {
        let store = Self::database()?;
        self.listed(&store, store.runs(), filters, true).await
    }

    /// Runs that failed, or that have an entry that failed for good, newest first. A failed run's
    /// `currentEntry` is the entry that failed.
    pub async fn failures(&self, filters: &RunFilters) -> laravel::Result<Paginated<RunSummary>> {
        let store = Self::database()?;
        self.listed(&store, failures_query(&store), filters, false)
            .await
    }

    /// Unfinished runs that aren't running now: queued, sleeping, waiting for a resume, or waiting to
    /// retry a step, newest first. A waiting run whose pending entry doesn't say why is listed too,
    /// with activity `unknown`.
    pub async fn waiting(&self, filters: &RunFilters) -> laravel::Result<Paginated<RunSummary>> {
        let store = Self::database()?;
        let query = store
            .runs()
            .filter(col("status").is_in(["pending", "waiting"]));
        self.listed(&store, query, filters, false).await
    }

    async fn listed(
        &self,
        store: &DatabaseStore,
        query: Builder,
        filters: &RunFilters,
        by_status: bool,
    ) -> laravel::Result<Paginated<RunSummary>> {
        match self.page(store, query, filters, by_status).await {
            Ok(page) => Ok(page),
            Err(error) if error.is::<ReaderError>() => Err(error),
            Err(error) => Err(Self::diagnose(store, error).await),
        }
    }

    async fn page(
        &self,
        store: &DatabaseStore,
        query: Builder,
        filters: &RunFilters,
        by_status: bool,
    ) -> laravel::Result<Paginated<RunSummary>> {
        let scope = self.scope(store);
        let policy = Self::policy();
        let per_page = filters
            .per_page
            .unwrap_or(DEFAULT_PER_PAGE)
            .clamp(1, MAX_PER_PAGE);
        let (query, searched) =
            filtered(store, query, filters, by_status, scope.read_at, &policy).await?;

        let paged = match filters
            .cursor
            .as_deref()
            .map(str::trim)
            .filter(|cursor| !cursor.is_empty())
        {
            Some(cursor) => {
                let after = cursor.parse::<RunId>().map_err(|_| {
                    ReaderError::InvalidFilter(
                        "the cursor isn't a run's ID; start from the first page".into(),
                    )
                    .into_error()
                })?;
                query.clone().filter(col("id").lt(after.to_string()))
            }
            None => query.clone(),
        };
        let mut rows = store
            .run_rows(
                paged
                    .order_by(col("id").desc())
                    .limit(u64::from(per_page) + 1),
            )
            .await?;
        let next_cursor = if rows.len() > per_page as usize {
            rows.truncate(per_page as usize);
            rows.last().map(|run| run.id.clone())
        } else {
            None
        };

        let ids: Vec<String> = rows.iter().map(|run| run.id.clone()).collect();
        let mut heads = store.step_heads(&ids, false).await?;
        let attributes = store.attribute_rows(&ids).await?;
        let resumed = store.resumed_runs(&ids).await?;
        for run in &mut rows {
            run.resumed = Some(resumed.contains(&run.id));
            run.cut = heads.unread.remove(&run.id);
        }
        let mut bounds = Vec::new();
        let unread = rows.iter().filter(|run| run.cut.is_some()).count();
        if unread > 0 {
            bounds.push(ReadBound::cut(
                "pageEntries",
                "Journal entries of the runs on this page",
                MAX_PAGE_ENTRIES,
                heads.steps.values().map(|steps| steps.len() as u64).sum(),
                Known::unknown("Spinto didn't add them up"),
                format!("{} a longer journal than was left to read, so the current entry, the tries and the tokens waited for are unknown here. A run's own page reads the newest entries.", if unread == 1 { "1 of the runs has".to_owned() } else { format!("{unread} of the runs have") }),
            ));
        }
        let total = match store.bounded_count(query, COUNT_CAP).await? {
            Some(_) if searched.is_some() => Known::unknown(
                "the search didn't reach every label value, so runs labelled with the others aren't counted",
            ),
            Some(total) => Known::value(total),
            None => Known::unknown(format!(
                "more than {COUNT_CAP} runs match; Spinto stops counting there"
            )),
        };

        let items = rows
            .iter()
            .map(|run| {
                derive::summary(
                    run,
                    heads
                        .steps
                        .get(&run.id)
                        .map(Vec::as_slice)
                        .unwrap_or_default(),
                    attributes.get(&run.id).unwrap_or(&BTreeMap::new()),
                    &scope,
                    &policy,
                )
            })
            .collect();

        Ok(Paginated {
            items,
            per_page,
            next_cursor,
            total,
            bounds: bounds.into_iter().chain(searched).collect(),
        })
    }

    /// One run with its journal, waits, timeline and observed graph, checked against the runtime.
    /// `None` when the store has no run with the ID.
    pub async fn run(&self, id: &str) -> laravel::Result<Option<RunDetail>> {
        Ok(self.run_and_names(id).await?.map(|(detail, _)| detail))
    }

    /// [`Reader::run`], with the names it replaced, for whatever else names the run's entries.
    pub(crate) async fn run_and_names(
        &self,
        id: &str,
    ) -> laravel::Result<Option<(RunDetail, Names)>> {
        let Ok(run_id) = id.trim().parse::<RunId>() else {
            return Ok(None);
        };
        let id = run_id.to_string();
        let policy = Self::policy();
        let clock = || laravel::now().timestamp();
        let began = clock();

        match Self::store()? {
            Store::Database(store) => {
                let scope = self.scope(&store);
                let record = match store.record(&id).await {
                    Ok(record) => record,
                    Err(error) => return Err(Self::diagnose(&store, error).await),
                };
                let Some(mut record) = record else {
                    return Ok(None);
                };

                let mut rereads = 0;
                let mut agreement = agrees(&record, run_id).await;
                // An unfinished run may advance between the two reads, so read it once more.
                if agreement.outcome == CheckOutcome::Fail
                    && !RunStatus::from_raw(&record.run.status).has_ended()
                    && let Ok(Some(again)) = store.record(&id).await
                {
                    rereads = 1;
                    record = again;
                    agreement = agrees(&record, run_id).await;
                    if agreement.outcome == CheckOutcome::Pass {
                        agreement.detail.push_str(" (The first read differed while the run advanced, so Spinto read it again.)");
                    }
                }

                let mut detail = derive::detail(&record, &scope, &policy);
                let observed = crate::observations::observe(&mut detail, &mut record.names).await;
                detail.facts.reconciliation = ReconciliationFact {
                    outcome: agreement.outcome,
                    detail: agreement.detail.clone(),
                };
                let asked = agreement.outcome != CheckOutcome::Blocked;
                detail.evidence.push(agreement);
                let schema = store.schema().await;
                detail.evidence.push(EvidenceCheck {
                    id: "schema".into(),
                    label: "Store schema".into(),
                    outcome: schema.outcome,
                    detail: schema.detail,
                    source: Source::WorkflowStore,
                });
                if let Some(cut) = &record.run.cut {
                    detail.evidence.push(EvidenceCheck {
                        id: "journal-limit".into(),
                        label: "Journal limit".into(),
                        outcome: CheckOutcome::Blocked,
                        detail: format!(
                            "The run has {} journal entries; Spinto shows the newest {}. {}.",
                            cut.entries,
                            cut.read,
                            derive::unread_label(cut)
                        ),
                        source: Source::WorkflowStore,
                    });
                }
                if let Some(purged) = purge_check(&record) {
                    detail.evidence.push(purged);
                }
                detail.evidence.push(observed);
                let also = [
                    record.waits.is_some().then_some("its tokens"),
                    record.resumes.is_some().then_some("their values' times"),
                    observed_at_all(&detail).then_some("Spinto's observations"),
                    asked.then_some("the runtime's own answer"),
                ];
                let also: Vec<&str> = also.into_iter().flatten().collect();
                detail.facts.snapshot = facts::snapshot(&scope, &also, (began, clock()), rereads);

                Ok(Some((detail, record.names)))
            }
            Store::Other { name, driver } => {
                let Some(info) = laravel::workflow::find(run_id).await? else {
                    return Ok(None);
                };
                let scope = Scope {
                    store: name.clone(),
                    connection: None,
                    tables: Tables::default(),
                    read_at: self.now(),
                    source: Source::RuntimeApi,
                };
                let mut record = from_info(&info);
                let mut detail = derive::detail(&record, &scope, &policy);
                let observed = crate::observations::observe(&mut detail, &mut record.names).await;
                let detail_text = format!(
                    "The `{name}` store uses the `{driver}` driver, so Spinto read the run through `laravel::workflow::find` itself; there is no second source to compare."
                );
                detail.facts.reconciliation.detail.clone_from(&detail_text);
                detail.evidence.push(EvidenceCheck {
                    id: "runtime-agreement".into(),
                    label: "Agrees with the runtime".into(),
                    outcome: CheckOutcome::NotRun,
                    detail: detail_text,
                    source: Source::RuntimeApi,
                });
                detail.evidence.push(EvidenceCheck {
                    id: "schema".into(),
                    label: "Store schema".into(),
                    outcome: CheckOutcome::NotRun,
                    detail: format!(
                        "The store `{name}` isn't a database store, so it has no tables to check."
                    ),
                    source: Source::RuntimeApi,
                });
                if let Some(purged) = purge_check(&record) {
                    detail.evidence.push(purged);
                }
                detail.evidence.push(observed);
                let also: &[&str] = if observed_at_all(&detail) {
                    &["Spinto's observations"]
                } else {
                    &[]
                };
                detail.facts.snapshot = facts::snapshot(&scope, also, (began, clock()), 0);

                Ok(Some((detail, record.names)))
            }
        }
    }

    /// One run's journal entries, newest first, a page at a time: the way to the entries
    /// [`Reader::run`] leaves out of a long journal. `cursor` is a page's `nextCursor`, or the one of
    /// the run detail's `journal` bound. An entry's key only grows, so entries recorded while you
    /// page are before the first page, and no other entry moves. `None` when there is no such run.
    pub async fn journal(
        &self,
        id: &str,
        cursor: Option<&str>,
        per_page: Option<u32>,
    ) -> laravel::Result<Option<Paginated<Entry>>> {
        let store = Self::database()?;
        let Ok(run_id) = id.trim().parse::<RunId>() else {
            return Ok(None);
        };
        match self
            .journal_from(&store, &run_id.to_string(), cursor, per_page)
            .await
        {
            Err(error) if !error.is::<ReaderError>() => Err(Self::diagnose(&store, error).await),
            read => read,
        }
    }

    async fn journal_from(
        &self,
        store: &DatabaseStore,
        id: &str,
        cursor: Option<&str>,
        per_page: Option<u32>,
    ) -> laravel::Result<Option<Paginated<Entry>>> {
        let per_page = per_page.unwrap_or(DEFAULT_PER_PAGE).clamp(1, MAX_PER_PAGE);
        let before = cursor
            .map(|cursor| crate::cursor::decode::<i64>(cursor, |_| true))
            .transpose()?;
        let mut runs = store
            .run_rows(store.runs().filter(col("id").eq(id)))
            .await?;
        let Some(mut run) = runs.pop() else {
            return Ok(None);
        };
        let mut steps = store
            .entries_before(id, before, u64::from(per_page) + 1)
            .await?;
        let next_cursor = if steps.len() > per_page as usize {
            steps.truncate(per_page as usize);
            steps.last().map(|step| crate::cursor::encode(&step.id))
        } else {
            None
        };
        let Some(oldest) = steps.last().map(|step| step.id) else {
            return Ok(Some(Paginated {
                items: Vec::new(),
                per_page,
                next_cursor,
                total: Known::value(store.count_before(id, i64::MAX).await?),
                bounds: Vec::new(),
            }));
        };
        let earlier = store.count_before(id, oldest).await?;
        steps.reverse();
        derive::show_names(&mut Names::default(), &mut steps, &mut [], &mut []);
        // Entries are numbered from their place in the whole journal.
        run.cut = (earlier > 0).then_some(JournalCut {
            entries: earlier + steps.len() as u64,
            read: steps.len() as u64,
            pending_unread: true,
            last_started_at: None,
            last_finished_at: None,
            earlier: None,
        });
        let mut items = derive::entries(&run, &steps, &self.scope(store), &Self::policy());
        items.reverse();

        Ok(Some(Paginated {
            items,
            per_page,
            next_cursor,
            total: Known::value(store.count_before(id, i64::MAX).await?),
            bounds: Vec::new(),
        }))
    }

    /// The workflow names in the store, the first [`MAX_WORKFLOWS`] of them, with their run counts and
    /// the entry names their newest [`DEFINITION_SAMPLE`] runs reached.
    /// [`Reader::bounded_definitions`] says when a limit left something out. `registered` is
    /// unsupported: Spinto only sees names in stored runs.
    pub async fn definitions(&self) -> laravel::Result<Vec<WorkflowDefinition>> {
        Ok(self.bounded_definitions().await?.0)
    }

    /// [`Reader::definitions`], with what a limit left out. The bounds are empty when nothing was.
    pub async fn bounded_definitions(
        &self,
    ) -> laravel::Result<(Vec<WorkflowDefinition>, Vec<ReadBound>)> {
        let store = Self::database()?;
        match self.definitions_from(&store).await {
            Ok(definitions) => Ok(definitions),
            Err(error) => Err(Self::diagnose(&store, error).await),
        }
    }

    async fn definitions_from(
        &self,
        store: &DatabaseStore,
    ) -> laravel::Result<(Vec<WorkflowDefinition>, Vec<ReadBound>)> {
        let mut named: Vec<(String, i64, Timestamp, Timestamp)> = store
            .runs()
            .select((
                "workflow",
                col("*").count().alias("runs"),
                col("created_at").min().alias("first_seen"),
                col("created_at").max().alias("last_seen"),
            ))
            .group_by(["workflow"])
            .order_by("workflow")
            .limit(MAX_WORKFLOWS + 1)
            .get()
            .await?;
        let mut bounds = Vec::new();
        if named.len() as u64 > MAX_WORKFLOWS {
            named.truncate(MAX_WORKFLOWS as usize);
            bounds.push(ReadBound::cut(
                "workflows",
                "Workflows",
                MAX_WORKFLOWS,
                MAX_WORKFLOWS,
                Known::unknown("Spinto didn't count them"),
                format!("The first {MAX_WORKFLOWS} by name are listed. Others weren't read."),
            ));
        }
        // The runtime writes six statuses. An unrecognized one counts too, up to this many.
        let limit = MAX_WORKFLOWS * 20;
        let mut statuses: Vec<(String, String, i64)> = store
            .runs()
            .when_some(named.last(), |query, (last, _, _, _)| {
                query.filter(col("workflow").le(last.as_str()))
            })
            .select(("workflow", "status", col("*").count().alias("runs")))
            .group_by(["workflow", "status"])
            .order_by("workflow")
            .limit(limit + 1)
            .get()
            .await?;
        if statuses.len() as u64 > limit {
            statuses.truncate(limit as usize);
            bounds.push(ReadBound::cut(
                "workflowStatuses",
                "Runs of each workflow by status",
                limit,
                limit,
                Known::unknown("Spinto didn't count them"),
                "The last workflows by name may be missing statuses. Their run counts are whole.",
            ));
        }

        let mut definitions = Vec::new();
        let mut unread = 0;
        for (name, runs, first_seen, last_seen) in named {
            let ids: Vec<String> = store
                .runs()
                .filter(col("workflow").eq(name.as_str()))
                .order_by(col("id").desc())
                .limit(DEFINITION_SAMPLE)
                .pluck("id")
                .await?;
            let heads = store.step_heads(&ids, false).await?;
            unread += heads.unread.len();
            // Oldest run first, so an entry's first appearance is the earliest observed.
            let sequences: Vec<Vec<String>> = ids
                .iter()
                .rev()
                .filter_map(|id| heads.steps.get(id))
                .map(|steps| {
                    let mut steps: Vec<&StepRow> = steps
                        .iter()
                        .filter(|step| matches!(step.kind.as_str(), "step" | "sleep"))
                        .collect();
                    steps.sort_by_key(|step| (step.started_at, step.id));
                    steps.into_iter().map(|step| step.name.clone()).collect()
                })
                .collect();

            definitions.push(WorkflowDefinition {
                registered: Known::unsupported(
                    "Spinto sees workflow names only in stored runs; the host application doesn't register its workflow types with Spinto",
                ),
                runs: u64::try_from(runs).unwrap_or(0),
                first_seen: Known::value(first_seen),
                last_seen: Known::value(last_seen),
                by_status: statuses
                    .iter()
                    .filter(|(workflow, _, _)| *workflow == name)
                    .map(|(_, status, runs)| (status.clone(), u64::try_from(*runs).unwrap_or(0)))
                    .collect(),
                observed_entries: observed_order(&sequences),
                name,
            });
        }
        if unread > 0 {
            bounds.push(ReadBound::cut(
                "workflowEntries",
                "Journal entries of each workflow's newest runs",
                MAX_PAGE_ENTRIES,
                MAX_PAGE_ENTRIES,
                Known::unknown("Spinto didn't add them up"),
                format!("{unread} runs have a longer journal than was left to read, so entries only they reached aren't among the observed entries."),
            ).window(format!("the newest {DEFINITION_SAMPLE} runs of each workflow")));
        }

        Ok((definitions, bounds))
    }
}

impl Default for Reader {
    fn default() -> Self {
        Self::new()
    }
}

/// Every run status the runtime writes.
fn statuses() -> [&'static str; 6] {
    [
        "pending",
        "running",
        "waiting",
        "completed",
        "failed",
        "cancelled",
    ]
}

fn activity_key(activity: Activity) -> &'static str {
    match activity {
        Activity::Queued => "queued",
        Activity::Running => "running",
        Activity::Sleeping => "sleeping",
        Activity::AwaitingResume => "awaitingResume",
        Activity::RetryScheduled => "retryScheduled",
        Activity::Overdue => "overdue",
        Activity::AwaitingWorker => "awaitingWorker",
        Activity::LeaseLapsed => "leaseLapsed",
        Activity::Finished => "finished",
        Activity::Unknown => "unknown",
    }
}

/// When a range starts, or `None` for `all`.
pub(crate) fn since(range: &str, now: Timestamp) -> laravel::Result<Option<Timestamp>> {
    let hours: i64 = match range {
        "all" => return Ok(None),
        "1h" => 1,
        "24h" => 24,
        "7d" => 24 * 7,
        "30d" => 24 * 30,
        other => {
            return Err(ReaderError::InvalidFilter(format!(
                "the range `{other}` isn't one of 1h, 24h, 7d, 30d or all"
            ))
            .into_error());
        }
    };
    let micros = now.as_microsecond() - hours * 3_600 * 1_000_000;

    Ok(Some(
        Timestamp::from_microsecond(micros).unwrap_or(Timestamp::MIN),
    ))
}

/// Runs that failed, or that have an entry that failed for good.
fn failures_query(store: &DatabaseStore) -> Builder {
    let failed_entries = store
        .steps()
        .filter(col("status").eq("failed"))
        .select(["run_id"]);

    store
        .runs()
        .filter(col("status").eq("failed") | col("id").is_in(failed_entries))
}

/// Apply the explorer's filters. `by_status` is false for lists that choose their own statuses.
///
/// Attribute values match only as the pages show them (R2): a value under a secret name, or one
/// the redaction would replace, is never matched, so neither the list nor its total can confirm a
/// guess. The policy needs Rust, not SQL, so a search first reads the distinct name and value
/// pairs that contain it, keeps the ones the pages show unchanged, and then matches those exactly.
/// The condition is the same for every page, so the count and the cursor stay exact.
async fn filtered(
    store: &DatabaseStore,
    mut query: Builder,
    filters: &RunFilters,
    by_status: bool,
    now: Timestamp,
    policy: &PayloadPolicy,
) -> laravel::Result<(Builder, Option<ReadBound>)> {
    let mut searched = None;
    let given = |value: &Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty() && *value != "all")
            .map(str::to_owned)
    };

    if by_status && let Some(status) = given(&filters.status) {
        query = query.filter(col("status").eq(status));
    }
    if let Some(workflow) = given(&filters.workflow) {
        query = query.filter(col("workflow").eq(workflow));
    }
    if let Some(attribute) = given(&filters.attribute) {
        let Some((name, value)) = attribute.split_once('=') else {
            return Err(ReaderError::InvalidFilter(format!(
                "the attribute filter `{attribute}` isn't `name=value`"
            ))
            .into_error());
        };
        let (name, value) = (name.trim(), value.trim());
        query = if shown_as_stored(policy, name, value) {
            let labelled = store
                .attributes()
                .filter(col("name").eq(name) & col("value").eq(value))
                .select(["run_id"]);
            query.filter(col("id").is_in(labelled))
        } else {
            query.filter(col("id").is_in(Vec::<String>::new()))
        };
    }
    if let Some(search) = given(&filters.search) {
        let mut pairs: Vec<(String, String)> = store
            .attributes()
            .filter(col("value").contains(&search))
            .select(["name", "value"])
            .distinct()
            .order_by("value")
            .order_by("name")
            .limit(SEARCHED_VALUES + 1)
            .get()
            .await?;
        if pairs.len() as u64 > SEARCHED_VALUES {
            pairs.truncate(SEARCHED_VALUES as usize);
            searched = Some(ReadBound::cut(
                "searchedValues",
                "Label values that contain the search",
                SEARCHED_VALUES,
                SEARCHED_VALUES,
                Known::unknown("Spinto didn't count them"),
                format!(
                    "The search matched more than {SEARCHED_VALUES} different label values. Runs labelled with the others aren't listed or counted. Search for more of the value to narrow it."
                ),
            ));
        }
        let (names, values): (Vec<String>, Vec<String>) = pairs
            .into_iter()
            .filter(|(name, value)| shown_as_stored(policy, name, value))
            .unzip();
        let matching = store
            .attributes()
            .filter(col("name").is_in(names) & col("value").is_in(values))
            .select(["run_id"]);
        let condition: Condition = col("id").starts_with(&search)
            | col("workflow").contains(&search)
            | col("id").is_in(matching);
        query = query.filter(condition);
    }
    if let Some(range) = filters
        .range
        .as_deref()
        .map(str::trim)
        .filter(|range| !range.is_empty())
        && let Some(since) = since(range, now)?
    {
        query = query.filter(col("created_at").ge(since));
    }

    Ok((query, searched))
}

/// Whether the pages show an attribute as stored: its name isn't replaced or secret, and the
/// redaction leaves the value alone.
fn shown_as_stored(policy: &PayloadPolicy, name: &str, value: &str) -> bool {
    !Names::replaces(name) && !policy.is_secret_key(name) && policy.text(value) == value
}

/// The bound of durations measured on a sample.
pub(crate) fn sampled_durations(of: &str) -> ReadBound {
    ReadBound::cut(
        "durations",
        "Durations",
        DURATION_SAMPLE,
        DURATION_SAMPLE,
        Known::unknown("Spinto didn't count them"),
        format!("Percentiles and the maximum are over the newest {DURATION_SAMPLE} {of}."),
    )
    .window(format!("the newest {DURATION_SAMPLE} {of}"))
}

/// Durations in milliseconds, with nearest-rank percentiles.
pub(crate) fn duration_stats(mut durations: Vec<i64>) -> DurationStats {
    durations.sort_unstable();
    let count = durations.len() as u64;
    let rank = |percent: u64| -> Known<i64> {
        if durations.is_empty() {
            return Known::None;
        }
        let rank = (percent * count).div_ceil(100).max(1);
        Known::value(
            durations[usize::try_from(rank - 1)
                .unwrap_or(0)
                .min(durations.len() - 1)],
        )
    };

    DurationStats {
        count,
        p50_ms: rank(50),
        p95_ms: rank(95),
        max_ms: durations.last().copied().map_or(Known::None, Known::value),
    }
}

/// Merge the entry names of several runs into one order: by the earliest position a name had in
/// any run, then by when it was first seen.
pub fn observed_order(sequences: &[Vec<String>]) -> Vec<String> {
    let mut seen: Vec<(String, usize, usize)> = Vec::new();
    let mut appearance = 0;
    for sequence in sequences {
        for (position, name) in sequence.iter().enumerate() {
            match seen.iter_mut().find(|(known, _, _)| known == name) {
                Some((_, earliest, _)) => *earliest = (*earliest).min(position),
                None => {
                    seen.push((name.clone(), position, appearance));
                    appearance += 1;
                }
            }
        }
    }
    seen.sort_by_key(|(_, position, appearance)| (*position, *appearance));

    seen.into_iter().map(|(name, _, _)| name).collect()
}

/// Whether Spinto's observations were read, not whether there are any.
fn observed_at_all(detail: &RunDetail) -> bool {
    detail.facts.observation.availability != ObservationAvailability::Unavailable
}

/// Ask the runtime for the run and compare. A cut journal isn't compared: the runtime returns a run's
/// whole journal at once, and there is more of it than Spinto reads.
async fn agrees(record: &RunRecord, run_id: RunId) -> EvidenceCheck {
    if let Some(cut) = &record.run.cut {
        return EvidenceCheck {
            id: "runtime-agreement".into(),
            label: "Agrees with the runtime".into(),
            outcome: CheckOutcome::Blocked,
            detail: format!(
                "Spinto didn't ask the runtime: `laravel::workflow::find` returns a run's whole journal at once, and this one has {} entries, more than the {MAX_ENTRIES} Spinto reads.",
                cut.entries
            ),
            source: Source::RuntimeApi,
        };
    }

    runtime_agreement(record, &laravel::workflow::find(run_id).await)
}

/// Compare the store's rows with what `laravel::workflow::find` returns for the run.
fn runtime_agreement(record: &RunRecord, info: &laravel::Result<Option<RunInfo>>) -> EvidenceCheck {
    let check = |outcome, detail: String| EvidenceCheck {
        id: "runtime-agreement".into(),
        label: "Agrees with the runtime".into(),
        outcome,
        detail,
        source: Source::RuntimeApi,
    };
    let info = match info {
        Ok(Some(info)) => info,
        Ok(None) => {
            return check(
                CheckOutcome::Fail,
                format!(
                    "The store has run {}, but `laravel::workflow::find` found no such run.",
                    record.run.id
                ),
            );
        }
        Err(error) => {
            return check(
                CheckOutcome::Blocked,
                format!("`laravel::workflow::find` failed: {error}"),
            );
        }
    };

    let mut differences = Vec::new();
    if info.status().as_str() != record.run.status {
        differences.push(format!(
            "status: the store has `{}`, the runtime `{}`",
            record.run.status,
            info.status().as_str()
        ));
    }
    // The runtime's entries, with their names shown the way the store's are.
    let steps = from_info(info).steps;
    if steps.len() != record.steps.len() {
        differences.push(format!(
            "entries: the store has {}, the runtime {}",
            record.steps.len(),
            steps.len()
        ));
    }
    for (index, (row, step)) in record.steps.iter().zip(&steps).enumerate() {
        let theirs = (
            step.kind.as_str(),
            step.name.as_str(),
            step.status.as_str(),
            step.tries,
        );
        let ours = (
            row.kind.as_str(),
            row.name.as_str(),
            row.status.as_str(),
            row.tries,
        );
        if theirs != ours {
            differences.push(format!(
                "entry {index}: the store has {} `{}` {} with {} tries, the runtime {} `{}` {} with {} tries",
                ours.0, ours.1, ours.2, ours.3, theirs.0, theirs.1, theirs.2, theirs.3
            ));
        }
    }

    if differences.is_empty() {
        check(
            CheckOutcome::Pass,
            format!(
                "`laravel::workflow::find` agrees with the store's rows: status `{}`, {} entries, each with the same kind, name, status and tries.",
                record.run.status,
                record.steps.len()
            ),
        )
    } else {
        let shown = differences.len().min(5);
        check(
            CheckOutcome::Fail,
            format!(
                "`laravel::workflow::find` disagrees with the store's rows. {}{}",
                differences[..shown].join("; "),
                if differences.len() > shown {
                    format!("; and {} more", differences.len() - shown)
                } else {
                    String::new()
                }
            ),
        )
    }
}

/// For a run started with `purge_when_finished`: whether the store deleted what it should have.
fn purge_check(record: &RunRecord) -> Option<EvidenceCheck> {
    let run = &record.run;
    if !run.purge_data {
        return None;
    }
    let check = |outcome, detail: String| EvidenceCheck {
        id: "purged".into(),
        label: "Purged data".into(),
        outcome,
        detail,
        source: Source::WorkflowStore,
    };
    if !RunStatus::from_raw(&run.status).has_ended() {
        return Some(check(
            CheckOutcome::NotRun,
            "The run was started with `purge_when_finished`: the store deletes its input, context, output, error, and its entries' outputs and errors when it finishes.".into(),
        ));
    }
    if record.payloads.input.is_none() {
        return Some(check(
            CheckOutcome::Pass,
            "The runtime reports the run's data as purged when it finished.".into(),
        ));
    }

    let mut kept = Vec::new();
    if record.payloads.input.as_deref() != Some("null") {
        kept.push("input".to_owned());
    }
    if record.payloads.context.as_deref() != Some("{}") {
        kept.push("context".to_owned());
    }
    if record.payloads.output.is_some() {
        kept.push("output".to_owned());
    }
    if run.error.is_some() && run.status != "cancelled" {
        kept.push("error".to_owned());
    }
    let entries = record
        .steps
        .iter()
        .filter(|step| step.output.is_some() || step.error.is_some())
        .count();
    if entries > 0 {
        kept.push(format!("{entries} entries' outputs or errors"));
    }

    if kept.is_empty()
        && let Some(cut) = &run.cut
    {
        return Some(check(
            CheckOutcome::Blocked,
            format!(
                "The newest {} of the run's {} entries have no outputs or errors left. The others weren't read.",
                cut.read, cut.entries
            ),
        ));
    }

    Some(if kept.is_empty() {
        check(
            CheckOutcome::Pass,
            "The store deleted the run's input, context, output and error, and its entries' outputs and errors, when it finished. A cancelled run keeps its reason.".into(),
        )
    } else {
        check(
            CheckOutcome::Fail,
            format!(
                "The run is marked purged, but the store still holds its {}.",
                kept.join(", ")
            ),
        )
    })
}

/// A run as `laravel::workflow::find` returns it, for stores Spinto can't read directly.
fn from_info(info: &RunInfo) -> RunRecord {
    let purged = info.purged();
    let output = info
        .output::<serde_json::Value>()
        .ok()
        .flatten()
        .and_then(|output| serde_json::to_string(&output).ok());

    let mut record = RunRecord {
        run: RunRow {
            id: info.id().to_string(),
            workflow: info.workflow().to_owned(),
            connection: "unknown".into(),
            queue: "unknown".into(),
            status: info.status().as_str().to_owned(),
            error: info.error().map(str::to_owned),
            wake_at: info.wake_at(),
            leased_until: None,
            created_at: info.created_at(),
            finished_at: info.finished_at(),
            purge_data: purged,
            resumed: None,
            cut: None,
        },
        payloads: RunPayloads {
            input: None,
            context: None,
            output,
        },
        steps: info
            .steps()
            .iter()
            .enumerate()
            .map(|(index, step)| StepRow {
                id: i64::try_from(index).unwrap_or(i64::MAX),
                kind: step.kind().as_str().to_owned(),
                name: step.name().to_owned(),
                status: step.status().as_str().to_owned(),
                tries: i64::from(step.tries()),
                output: None,
                error: step.error().map(str::to_owned),
                wake_at: step.wake_at(),
                started_at: step.started_at(),
                finished_at: step.finished_at(),
                output_read: false,
                // A purged run's waits all lose their outputs, so the runtime's flag can't tell.
                timed_out: (!purged).then(|| step.timed_out()),
            })
            .collect(),
        attributes: info.attributes().clone(),
        waits: None,
        resumes: None,
        bounds: Vec::new(),
        names: Names::default(),
    };
    derive::show_names(&mut record.names, &mut record.steps, &mut [], &mut []);

    record
}
