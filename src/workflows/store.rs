//! Reading the database workflow store's tables. Every query here is a `select`, bounded by a
//! `limit` or by the run IDs of one page.

use std::collections::{BTreeMap, BTreeSet};

use laravel::db::{self, Builder, col};
use laravel::time::Timestamp;

use super::derive;
use super::redaction::Names;
use super::rows::{ResumeRow, RunPayloads, RunRecord, RunRow, StepRow, Tables, WaitRow};
use crate::contracts::{CheckOutcome, SchemaCheck};

/// How many IDs one `in (…)` list holds, within every database's limit on placeholders.
const CHUNK: usize = 200;

/// The most journal entries the run detail reads for one run.
pub const MAX_ENTRIES: u64 = 2_000;

/// The most journal entries a run list reads, across all the runs of a page.
pub const MAX_PAGE_ENTRIES: u64 = 20_000;

/// The columns of `workflow_runs` that run lists read.
const RUN_COLUMNS: [&str; 11] = [
    "id",
    "workflow",
    "connection",
    "queue",
    "status",
    "error",
    "wake_at",
    "leased_until",
    "created_at",
    "finished_at",
    "purge_data",
];

/// The columns Spinto reads from each table, for the schema check.
pub fn required_columns(tables: &Tables) -> [(&str, &'static [&'static str]); 5] {
    [
        (
            tables.runs.as_str(),
            &[
                "id",
                "workflow",
                "input",
                "context",
                "connection",
                "queue",
                "status",
                "output",
                "error",
                "wake_at",
                "leased_until",
                "created_at",
                "finished_at",
                "purge_data",
            ],
        ),
        (
            tables.steps.as_str(),
            &[
                "id",
                "run_id",
                "kind",
                "name",
                "status",
                "tries",
                "output",
                "error",
                "wake_at",
                "started_at",
                "finished_at",
            ],
        ),
        (
            tables.waits.as_str(),
            &["token", "run_id", "number", "resumed_at"],
        ),
        (
            tables.resumes.as_str(),
            &["run_id", "token", "number", "created_at"],
        ),
        (tables.attributes.as_str(), &["run_id", "name", "value"]),
    ]
}

#[derive(db::FromRow)]
struct RunColumns {
    id: String,
    workflow: String,
    connection: String,
    queue: String,
    status: String,
    error: Option<String>,
    wake_at: Option<Timestamp>,
    leased_until: Option<Timestamp>,
    created_at: Timestamp,
    finished_at: Option<Timestamp>,
    purge_data: bool,
}

impl From<RunColumns> for RunRow {
    fn from(row: RunColumns) -> Self {
        Self {
            id: row.id,
            workflow: row.workflow,
            connection: row.connection,
            queue: row.queue,
            status: row.status,
            error: row.error,
            wake_at: row.wake_at,
            leased_until: row.leased_until,
            created_at: row.created_at,
            finished_at: row.finished_at,
            purge_data: row.purge_data,
            resumed: false,
        }
    }
}

#[derive(db::FromRow)]
struct StepHead {
    id: i64,
    run_id: String,
    kind: String,
    name: String,
    status: String,
    tries: i64,
    wake_at: Option<Timestamp>,
    started_at: Timestamp,
    finished_at: Option<Timestamp>,
}

#[derive(db::FromRow)]
struct StepColumns {
    id: i64,
    kind: String,
    name: String,
    status: String,
    tries: i64,
    output: Option<String>,
    error: Option<String>,
    wake_at: Option<Timestamp>,
    started_at: Timestamp,
    finished_at: Option<Timestamp>,
}

/// One database workflow store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatabaseStore {
    pub name: String,
    pub connection: Option<String>,
    pub tables: Tables,
}

impl DatabaseStore {
    fn table(&self, name: &str) -> Builder {
        let query = db::table(name);
        match &self.connection {
            Some(connection) => query.connection(connection.clone()),
            None => query,
        }
    }

    pub fn runs(&self) -> Builder {
        self.table(&self.tables.runs)
    }

    pub fn steps(&self) -> Builder {
        self.table(&self.tables.steps)
    }

    pub fn attributes(&self) -> Builder {
        self.table(&self.tables.attributes)
    }

    fn waits(&self) -> Builder {
        self.table(&self.tables.waits)
    }

    fn resumes(&self) -> Builder {
        self.table(&self.tables.resumes)
    }

    fn connection(&self) -> laravel::Result<db::AnyConnection> {
        match &self.connection {
            Some(name) => db::connection(name),
            None => db::default_connection(),
        }
    }

    /// The runs a query selects, with the columns run lists read.
    pub async fn run_rows(&self, query: Builder) -> laravel::Result<Vec<RunRow>> {
        let rows: Vec<RunColumns> = query.select(RUN_COLUMNS).get().await?;

        Ok(rows.into_iter().map(RunRow::from).collect())
    }

    /// How many rows a query selects, counting no further than `cap`. `None` means more than `cap`.
    pub async fn bounded_count(&self, query: Builder, cap: u64) -> laravel::Result<Option<u64>> {
        let limited = query.unordered().select(["id"]).limit(cap + 1);
        let counted = self
            .table_source(db::sub(limited, "bounded"))
            .count()
            .await?;

        Ok((counted <= cap).then_some(counted))
    }

    fn table_source(&self, source: db::Source) -> Builder {
        let query = db::table(source);
        match &self.connection {
            Some(connection) => query.connection(connection.clone()),
            None => query,
        }
    }

    /// The journal entries of the given runs, without outputs and errors, in journal order.
    pub async fn step_heads(
        &self,
        ids: &[String],
    ) -> laravel::Result<BTreeMap<String, Vec<StepRow>>> {
        let mut steps: BTreeMap<String, Vec<StepRow>> = BTreeMap::new();
        let mut budget = MAX_PAGE_ENTRIES;
        for chunk in ids.chunks(CHUNK) {
            if budget == 0 {
                break;
            }
            let rows: Vec<StepHead> = self
                .steps()
                .filter(col("run_id").is_in(chunk))
                .select([
                    "id",
                    "run_id",
                    "kind",
                    "name",
                    "status",
                    "tries",
                    "wake_at",
                    "started_at",
                    "finished_at",
                ])
                .order_by("id")
                .limit(budget)
                .get()
                .await?;
            budget = budget.saturating_sub(rows.len() as u64);
            for row in rows {
                steps.entry(row.run_id).or_default().push(StepRow {
                    id: row.id,
                    kind: row.kind,
                    name: row.name,
                    status: row.status,
                    tries: row.tries,
                    output: None,
                    error: None,
                    wake_at: row.wake_at,
                    started_at: row.started_at,
                    finished_at: row.finished_at,
                    output_read: false,
                    timed_out: None,
                });
            }
        }
        for steps in steps.values_mut() {
            derive::show_names(&mut Names::default(), steps, &mut [], &mut []);
        }

        Ok(steps)
    }

    /// Which of the given runs hold a resumed value no worker has read yet.
    pub async fn resumed_runs(&self, ids: &[String]) -> laravel::Result<BTreeSet<String>> {
        let mut resumed = BTreeSet::new();
        for chunk in ids.chunks(CHUNK) {
            let runs: Vec<String> = self
                .waits()
                .filter(col("run_id").is_in(chunk))
                .filter(col("number").is_not_null())
                .filter(col("resumed_at").is_not_null())
                .pluck("run_id")
                .await?;
            resumed.extend(runs);
        }

        Ok(resumed)
    }

    /// The attributes of the given runs.
    pub async fn attribute_rows(
        &self,
        ids: &[String],
    ) -> laravel::Result<BTreeMap<String, BTreeMap<String, String>>> {
        let mut attributes: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for chunk in ids.chunks(CHUNK) {
            let rows: Vec<(String, String, String)> = self
                .attributes()
                .filter(col("run_id").is_in(chunk))
                .select(["run_id", "name", "value"])
                .get()
                .await?;
            for (run, name, value) in rows {
                attributes.entry(run).or_default().insert(name, value);
            }
        }

        Ok(attributes)
    }

    /// Everything the run detail reads for one run, or `None` when the store has no such run.
    /// The waits and resumes tables are optional: when they can't be read, the record says so.
    pub async fn record(&self, id: &str) -> laravel::Result<Option<RunRecord>> {
        let mut runs = self.run_rows(self.runs().filter(col("id").eq(id))).await?;
        let Some(mut run) = runs.pop() else {
            return Ok(None);
        };
        let (input, context, output): (String, String, Option<String>) = self
            .runs()
            .filter(col("id").eq(id))
            .select(["input", "context", "output"])
            .first()
            .await?
            .ok_or_else(|| {
                laravel::Error::msg(format!(
                    "the workflow run `{id}` disappeared while it was read"
                ))
            })?;
        let rows: Vec<StepColumns> = self
            .steps()
            .filter(col("run_id").eq(id))
            .select([
                "id",
                "kind",
                "name",
                "status",
                "tries",
                "output",
                "error",
                "wake_at",
                "started_at",
                "finished_at",
            ])
            .order_by("id")
            .limit(MAX_ENTRIES)
            .get()
            .await?;
        let mut steps: Vec<StepRow> = rows
            .into_iter()
            .map(|row| StepRow {
                id: row.id,
                kind: row.kind,
                name: row.name,
                status: row.status,
                tries: row.tries,
                output: row.output,
                error: row.error,
                wake_at: row.wake_at,
                started_at: row.started_at,
                finished_at: row.finished_at,
                output_read: true,
                timed_out: None,
            })
            .collect();
        let attributes = self
            .attribute_rows(&[id.to_owned()])
            .await?
            .remove(id)
            .unwrap_or_default();
        let mut waits: Option<Vec<WaitRow>> = self
            .waits()
            .filter(col("run_id").eq(id))
            .select(["token", "number", "resumed_at"])
            .order_by("token")
            .limit(MAX_ENTRIES)
            .get()
            .await
            .ok();
        let mut resumes: Option<Vec<ResumeRow>> = self
            .resumes()
            .filter(col("run_id").eq(id))
            .select(["token", "number", "created_at"])
            .order_by("token")
            .order_by("number")
            .limit(MAX_ENTRIES)
            .get()
            .await
            .ok();

        run.resumed = waits.as_ref().is_some_and(|waits| {
            waits
                .iter()
                .any(|wait| wait.number.is_some() && wait.resumed_at.is_some())
        });
        let mut names = Names::default();
        derive::show_names(
            &mut names,
            &mut steps,
            waits.as_deref_mut().unwrap_or_default(),
            resumes.as_deref_mut().unwrap_or_default(),
        );

        Ok(Some(RunRecord {
            run,
            payloads: RunPayloads {
                input: Some(input),
                context: Some(context),
                output,
            },
            steps,
            attributes,
            waits,
            resumes,
            names,
        }))
    }

    /// Whether each table has the columns Spinto reads. A missing table lists all its columns.
    pub async fn schema(&self) -> SchemaCheck {
        check_tables(
            self.connection(),
            &required_columns(&self.tables),
            " Run the migration with `laravel::workflow::tables!()`.",
        )
        .await
    }
}

/// Whether each table exists with the columns Spinto reads. A missing table lists all its columns.
/// `create` follows the list of missing tables and says how to create them, or is empty.
pub(crate) async fn check_tables(
    connection: laravel::Result<db::AnyConnection>,
    wanted: &[(&str, &[&str])],
    create: &str,
) -> SchemaCheck {
    let blocked = |detail| SchemaCheck {
        outcome: CheckOutcome::Blocked,
        missing: Vec::new(),
        detail,
    };
    let connection = match connection {
        Ok(connection) => connection,
        Err(error) => return blocked(format!("Spinto couldn't open the connection: {error}")),
    };

    let mut missing = Vec::new();
    let mut absent = Vec::new();
    for (table, columns) in wanted {
        let found = match connection.schema().columns(*table).await {
            Ok(found) => found,
            Err(error) => {
                return blocked(format!(
                    "Spinto couldn't read the columns of `{table}`: {error}"
                ));
            }
        };
        if found.is_empty() {
            absent.push((*table).to_owned());
            missing.extend(columns.iter().map(|column| format!("{table}.{column}")));
            continue;
        }
        missing.extend(
            columns
                .iter()
                .filter(|column| {
                    !found
                        .iter()
                        .any(|found| found.name.eq_ignore_ascii_case(column))
                })
                .map(|column| format!("{table}.{column}")),
        );
    }

    // Absent tables first: a table Spinto reads no columns of is missing without any column.
    if !absent.is_empty() {
        return SchemaCheck {
            outcome: CheckOutcome::Fail,
            detail: format!("These tables don't exist: {}.{create}", absent.join(", ")),
            missing,
        };
    }
    if !missing.is_empty() {
        return SchemaCheck {
            outcome: CheckOutcome::Fail,
            detail: format!("{} of the columns Spinto reads are missing.", missing.len()),
            missing,
        };
    }
    let checked = wanted
        .iter()
        .map(|(table, columns)| format!("{table} ({})", columns.len()))
        .collect::<Vec<_>>()
        .join(", ");
    SchemaCheck {
        outcome: CheckOutcome::Pass,
        missing,
        detail: format!("Every column Spinto reads is present: {checked}."),
    }
}
