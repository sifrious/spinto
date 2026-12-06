//! Reading the database workflow store's tables. Every query here is a `select`, bounded by a
//! `limit` or by the run IDs of one page.

use std::collections::{BTreeMap, BTreeSet};

use laravel::db::{self, Builder, col};
use laravel::time::Timestamp;

use super::derive;
use super::redaction::{Names, redact_text};
use super::rows::{
    JournalCut, ResumeRow, RunPayloads, RunRecord, RunRow, StepRow, Tables, WaitRow,
};
use crate::contracts::evidence::ReadBound;
use crate::contracts::{CheckOutcome, Known, RunStatus, SchemaCheck};

/// How many IDs one `in (…)` list holds, within every database's limit on placeholders.
const CHUNK: usize = 200;

/// The most journal entries the run detail reads for one run: its newest. The newest say where the
/// run is and how it ended, and one window leaves one hole, so nothing is concluded across it.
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
            resumed: None,
            cut: None,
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

const HEAD_COLUMNS: [&str; 9] = [
    "id",
    "run_id",
    "kind",
    "name",
    "status",
    "tries",
    "wake_at",
    "started_at",
    "finished_at",
];

impl From<StepHead> for StepRow {
    fn from(row: StepHead) -> Self {
        Self {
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
        }
    }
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
    /// `pending` reads only the pending ones, which decide what a waiting run waits for.
    ///
    /// Together the runs get [`MAX_PAGE_ENTRIES`], the shortest journals first, so one long journal
    /// can't use up the others' share. A run is read whole or not at all, and the ones that
    /// weren't are in `unread`.
    pub async fn step_heads(&self, ids: &[String], pending: bool) -> laravel::Result<Heads> {
        let of = |ids: &[String]| {
            self.steps()
                .filter(col("run_id").is_in(ids))
                .when(pending, |query| query.filter(col("status").eq("pending")))
        };
        let mut journals: Vec<(String, JournalCut)> = Vec::new();
        for chunk in ids.chunks(CHUNK) {
            let found: Vec<(String, i64, Option<Timestamp>, Option<Timestamp>)> = of(chunk)
                .select((
                    "run_id",
                    col("*").count().alias("entries"),
                    col("started_at").max().alias("last_started_at"),
                    col("finished_at").max().alias("last_finished_at"),
                ))
                .group_by(["run_id"])
                .get()
                .await?;
            journals.extend(found.into_iter().map(|(run, entries, started, finished)| {
                let cut = JournalCut {
                    entries: u64::try_from(entries).unwrap_or(0),
                    read: 0,
                    pending_unread: true,
                    last_started_at: started,
                    last_finished_at: finished,
                    earlier: None,
                };
                (run, cut)
            }));
        }
        journals.sort_by(|(a, one), (b, other)| (one.entries, a).cmp(&(other.entries, b)));

        let mut heads = Heads::default();
        let mut budget = MAX_PAGE_ENTRIES;
        let mut fits = Vec::new();
        for (run, cut) in journals {
            if cut.entries <= budget {
                budget -= cut.entries;
                fits.push((run, cut));
            } else {
                heads.unread.insert(run, cut);
            }
        }

        for chunk in fits.chunks(CHUNK) {
            let ids: Vec<String> = chunk.iter().map(|(run, _)| run.clone()).collect();
            // What was counted, and room for what the runs recorded since.
            let expected: u64 = chunk.iter().map(|(_, cut)| cut.entries).sum();
            let limit = expected + budget;
            let rows: Vec<StepHead> = of(&ids)
                .select(HEAD_COLUMNS)
                .order_by("id")
                .limit(limit + 1)
                .get()
                .await?;
            if rows.len() as u64 > limit {
                heads.unread.extend(chunk.iter().cloned());
                continue;
            }
            budget = limit - rows.len() as u64;
            for row in rows {
                let run = row.run_id.clone();
                heads.steps.entry(run).or_default().push(row.into());
            }
        }
        for steps in heads.steps.values_mut() {
            derive::show_names(&mut Names::default(), steps, &mut [], &mut []);
        }

        Ok(heads)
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
        let (mut steps, cut) = self.newest_entries(id).await?;
        let mut bounds = vec![journal_bound(&steps, cut.as_ref())];
        run.cut = cut;
        let attributes = self
            .attribute_rows(&[id.to_owned()])
            .await?
            .remove(id)
            .unwrap_or_default();
        let waits = self
            .waits()
            .filter(col("run_id").eq(id))
            .select(["token", "number", "resumed_at"])
            .order_by("token")
            .limit(MAX_ENTRIES + 1)
            .get()
            .await;
        let mut waits: Option<Vec<WaitRow>> = optional(&self.tables.waits, waits);
        let resumes = self
            .resumes()
            .filter(col("run_id").eq(id))
            .select(["token", "number", "created_at"])
            .order_by("token")
            .order_by("number")
            .limit(MAX_ENTRIES + 1)
            .get()
            .await;
        let mut resumes: Option<Vec<ResumeRow>> = optional(&self.tables.resumes, resumes);
        let mut waits_cut = false;
        if let Some(rows) = &mut waits {
            let mut bound = token_bound("waits", "Tokens the run owns", rows);
            waits_cut = bound.reason.is_some();
            if RunStatus::from_raw(&run.status).has_ended() {
                bound.total = Known::unavailable(ENDED_TOKENS);
                bound.window = Some("the tokens the run still owns".into());
            }
            bounds.push(bound);
        }
        if let Some(rows) = &mut resumes {
            bounds.push(token_bound("resumes", "Resumed values", rows));
        }

        run.resumed = match &waits {
            // Without the table, only a value that is there says something.
            None => steps
                .iter()
                .filter(|step| step.status == "pending")
                .any(|step| {
                    derive::value_for(step, resumes.as_deref().unwrap_or_default()).is_some()
                })
                .then_some(true),
            // The whole table says, as on the run lists.
            Some(_) if waits_cut => {
                let resumed = self.resumed_runs(&[id.to_owned()]).await;
                resumed.ok().map(|resumed| resumed.contains(id))
            }
            Some(rows) => Some(
                rows.iter()
                    .any(|wait| wait.number.is_some() && wait.resumed_at.is_some()),
            ),
        };
        let mut names = Names::default();
        // In the order the run reached them, the ones it reached first too.
        if let Some(earlier) = run.cut.as_mut().and_then(|cut| cut.earlier.as_mut()) {
            derive::show_names(&mut names, earlier, &mut [], &mut []);
        }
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
            bounds,
            names,
        }))
    }

    /// A run's newest [`MAX_ENTRIES`] journal entries, in journal order, and what that left out.
    async fn newest_entries(
        &self,
        run: &str,
    ) -> laravel::Result<(Vec<StepRow>, Option<JournalCut>)> {
        let mut rows = self.entries_before(run, None, MAX_ENTRIES + 1).await?;
        if rows.len() as u64 <= MAX_ENTRIES {
            rows.reverse();

            return Ok((rows, None));
        }
        rows.truncate(MAX_ENTRIES as usize);
        rows.reverse();

        let (first, last) = (rows[0].id, rows[rows.len() - 1].id);
        let limit = MAX_PAGE_ENTRIES - MAX_ENTRIES;
        let heads: Vec<StepHead> = self
            .steps()
            .filter(col("run_id").eq(run) & col("id").lt(first))
            .select(HEAD_COLUMNS)
            .order_by("id")
            .limit(limit + 1)
            .get()
            .await?;
        if heads.len() as u64 <= limit {
            let earlier: Vec<StepRow> = heads.into_iter().map(StepRow::from).collect();
            let journal = || earlier.iter().chain(&rows);
            let cut = JournalCut {
                entries: journal().count() as u64,
                read: MAX_ENTRIES,
                pending_unread: earlier.iter().any(|step| step.status == "pending"),
                last_started_at: journal().map(|step| step.started_at).max(),
                last_finished_at: journal().filter_map(|step| step.finished_at).max(),
                earlier: Some(earlier),
            };

            return Ok((rows, Some(cut)));
        }
        // Up to the newest entry read, so an entry recorded since doesn't count as unread.
        let journal = self
            .steps()
            .filter(col("run_id").eq(run) & col("id").le(last));
        let (entries, last_started_at, last_finished_at): (
            i64,
            Option<Timestamp>,
            Option<Timestamp>,
        ) = journal
            .select((
                col("*").count().alias("entries"),
                col("started_at").max().alias("last_started_at"),
                col("finished_at").max().alias("last_finished_at"),
            ))
            .first()
            .await?
            .unwrap_or_default();
        let pending: Option<i64> = self
            .steps()
            .filter(col("run_id").eq(run) & col("id").lt(first) & col("status").eq("pending"))
            .select(["id"])
            .value("id")
            .await?;
        let cut = JournalCut {
            entries: u64::try_from(entries).unwrap_or(0),
            read: MAX_ENTRIES,
            pending_unread: pending.is_some(),
            last_started_at,
            last_finished_at,
            earlier: None,
        };

        Ok((rows, Some(cut)))
    }

    /// A run's journal entries recorded before the one with the key `before`, newest first.
    pub async fn entries_before(
        &self,
        run: &str,
        before: Option<i64>,
        limit: u64,
    ) -> laravel::Result<Vec<StepRow>> {
        let rows: Vec<StepColumns> = self
            .steps()
            .filter(col("run_id").eq(run))
            .when_some(before, |query, before| query.filter(col("id").lt(before)))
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
            .order_by(col("id").desc())
            .limit(limit)
            .get()
            .await?;

        Ok(rows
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
            .collect())
    }

    /// How many of a run's entries were recorded before the one with the key `before`.
    pub async fn count_before(&self, run: &str, before: i64) -> laravel::Result<u64> {
        self.steps()
            .filter(col("run_id").eq(run) & col("id").lt(before))
            .count()
            .await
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

/// The journals [`DatabaseStore::step_heads`] read, by run, and the ones it didn't.
#[derive(Debug, Default)]
pub struct Heads {
    pub steps: BTreeMap<String, Vec<StepRow>>,
    pub unread: BTreeMap<String, JournalCut>,
}

/// Why a finished run's claimed tokens can't be counted.
const ENDED_TOKENS: &str = "the store deletes a run's tokens when it ends, so one it claimed and never waited for leaves no record";

/// The rows of a table the run detail can do without. Why they couldn't be read is in the
/// application's log.
fn optional<T>(table: &str, rows: laravel::Result<Vec<T>>) -> Option<Vec<T>> {
    rows.inspect_err(|error| {
        let error = redact_text(&error.to_string());
        tracing::warn!(error, table, "Spinto couldn't read a workflow table");
    })
    .ok()
}

fn journal_bound(steps: &[StepRow], cut: Option<&JournalCut>) -> ReadBound {
    let (id, label, returned) = ("journal", "Journal entries", steps.len() as u64);
    match cut {
        None => ReadBound::complete(id, label, MAX_ENTRIES, returned),
        Some(cut) => ReadBound::cut(
            id,
            label,
            MAX_ENTRIES,
            returned,
            Known::value(cut.entries),
            format!(
                "Spinto reads a run's newest {MAX_ENTRIES} entries. {}.",
                derive::unread_label(cut)
            ),
        )
        .window("the newest entries"),
    }
    .with_cursor(
        cut.and(steps.first())
            .map(|first| crate::cursor::encode(&first.id)),
    )
}

/// The bound of a read that asked for one row more than [`MAX_ENTRIES`], which this takes off.
fn token_bound<T>(id: &str, label: &str, rows: &mut Vec<T>) -> ReadBound {
    if rows.len() as u64 <= MAX_ENTRIES {
        return ReadBound::complete(id, label, MAX_ENTRIES, rows.len() as u64);
    }
    rows.truncate(MAX_ENTRIES as usize);

    ReadBound::cut(
        id,
        label,
        MAX_ENTRIES,
        MAX_ENTRIES,
        Known::unknown(format!("more than {MAX_ENTRIES}; Spinto didn't count them")),
        format!("Spinto reads {MAX_ENTRIES} of a run's, in token order. The others weren't read."),
    )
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
