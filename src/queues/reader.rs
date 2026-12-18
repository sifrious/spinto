use std::collections::BTreeMap;

use laravel::config::queue::FailedJobs as FailedJobStore;
use laravel::db::{self, Builder, col};
use laravel::http::StatusCode;
use laravel::queue::BatchId;
use laravel::time::Timestamp;

use super::rows::{
    BATCH_COLUMNS, BatchRow, FAILED_COLUMNS, FailedRow, MEMBER_COLUMNS, QueueTarget,
};
use super::{derive, probes};
use crate::config::SpintoConfig;
use crate::contracts::queues::{
    BatchDetail, BatchFilters, BatchState, BatchSummary, FailedJob, FailedJobFilters, FailedJobs,
    Platform, QueueCapabilities, QueueDepth, TableSource,
};
use crate::contracts::{CheckOutcome, EvidenceCheck, Known, Paginated, Source};
use crate::observations::OBSERVATION_TABLES;
use crate::workflows::{PayloadPolicy, ReaderError, check_tables};

/// Failed jobs or batches per page when the filters don't say.
pub const DEFAULT_PER_PAGE: u32 = 25;

/// The most failed jobs or batches one page shows.
pub const MAX_PER_PAGE: u32 = 100;

/// `total` counts matching rows up to this many, and says "more than" beyond it.
pub const COUNT_CAP: u64 = 10_000;

/// The most members one batch detail lists. Its counts by status cover every member.
pub const MAX_MEMBERS: u64 = 1_000;

/// Spinto's own observations table, which job history needs.
pub const OBSERVATIONS_TABLE: &str = "spinto_observations";

/// The `connection` value of the `cloud` driver's failed jobs, which Laravel Cloud keeps.
const CLOUD_DRIVER: &str = "cloud";

/// Reads queues, failed jobs and batches from what the runtime keeps. Read-only, always: it calls
/// `QueueManager::sizes` and `find_batch`, and selects from the failed job and batch tables named
/// in `config.queue`.
#[derive(Debug, Clone, Default)]
pub struct Queues {
    now: Option<Timestamp>,
}

impl Queues {
    /// What `laravel::queue::find_batch` returns for the batch, copied for the agreement check, with
    /// the error as text when the runtime can't answer.
    async fn runtime_batch(batch_id: BatchId) -> Result<Option<derive::RuntimeBatch>, String> {
        laravel::queue::find_batch(batch_id)
            .await
            .map(|found| found.as_ref().map(derive::RuntimeBatch::from))
            .map_err(|error| error.to_string())
    }

    pub fn new() -> Self {
        Self { now: None }
    }

    /// A reader that measures ages from `now` instead of the application's clock.
    #[must_use]
    pub fn at(now: Timestamp) -> Self {
        Self { now: Some(now) }
    }

    fn now(&self) -> Timestamp {
        self.now.unwrap_or_else(|| laravel::now().timestamp())
    }

    fn policy() -> PayloadPolicy {
        laravel::config()
            .get::<SpintoConfig>()
            .map_or_else(PayloadPolicy::default, PayloadPolicy::from_config)
    }

    /// Each configured connection's own queue, with its driver's counts. The drivers are asked
    /// together and have [`SIZES_TIMEOUT_SECONDS`](super::SIZES_TIMEOUT_SECONDS) between them, so
    /// one that's down delays nothing else. This never fails: each record's `probe` says what came
    /// of asking.
    pub async fn depths(&self) -> Vec<QueueDepth> {
        self.ask(&own_queues()).await
    }

    /// [`depths`](Self::depths), and the queues named as `(connection, queue)`, such as ones the
    /// workers serve besides a connection's own, in one read.
    pub async fn depths_and(&self, named: &[(String, String)]) -> laravel::Result<Vec<QueueDepth>> {
        let mut targets = own_queues();
        for (connection, queue) in named {
            targets.push(target(connection, queue)?);
        }

        Ok(self.ask(&targets).await)
    }

    /// One named queue on a configured connection, such as a queue the connection's workers serve
    /// besides its own. The connection's own queue is asked too, so a name that fails is told from a
    /// driver that does.
    pub async fn depth(&self, connection: &str, queue: &str) -> laravel::Result<QueueDepth> {
        let target = target(connection, queue)?;
        let own = own_queues()
            .into_iter()
            .filter(|own| own.connection == connection && own.queue != queue);
        let targets: Vec<QueueTarget> = own.chain([target]).collect();
        let mut depths = self.ask(&targets).await;

        Ok(depths.remove(depths.len() - 1))
    }

    async fn ask(&self, targets: &[QueueTarget]) -> Vec<QueueDepth> {
        let asked = probes::ask(&probes::of_application().await, targets).await;

        targets
            .iter()
            .zip(&asked)
            .map(|(target, asked)| derive::asked_depth(target, asked, self.now()))
            .collect()
    }

    /// The `failed_jobs` rows that match, newest first, with Laravel Cloud's place for the `cloud`
    /// connection's failed jobs.
    pub async fn failed_jobs(&self, filters: &FailedJobFilters) -> laravel::Result<FailedJobs> {
        let config = laravel::config();
        let settings = config.get::<SpintoConfig>();
        let cloud_url = settings.and_then(|settings| settings.cloud_url.as_deref());
        let cloud_connections: Vec<&String> = config
            .queue
            .connections
            .iter()
            .filter(|(_, connection)| connection.driver() == CLOUD_DRIVER)
            .map(|(name, _)| name)
            .collect();
        let cloud = if cloud_connections.is_empty() {
            Known::unsupported(
                "the application has no `cloud` queue connection, whose failed jobs Laravel Cloud keeps",
            )
        } else {
            Known::value(derive::cloud_link(cloud_url, "Queues, then Failed jobs"))
        };
        let connection = given(filters.connection.as_ref());
        let FailedJobStore::Database(store) = &config.queue.failed else {
            return Ok(FailedJobs {
                filters: filters.clone(),
                page: Known::unsupported(
                    "the application doesn't keep failed jobs: `config.queue.failed` is `FailedJobs::Discard`",
                ),
                actions: derive::failed_list_actions(false, !cloud_connections.is_empty()),
                cloud,
            });
        };
        let actions = derive::failed_list_actions(true, !cloud_connections.is_empty());

        if let Some(connection) = &connection
            && cloud_connections.contains(&connection)
        {
            return Ok(FailedJobs {
                filters: filters.clone(),
                page: Known::unsupported(format!(
                    "Laravel Cloud keeps the failed jobs of the `{connection}` connection; the runtime never writes them to `{}`",
                    store.table
                )),
                cloud,
                actions,
            });
        }

        let table = || on(db::table(store.table.as_str()), store.connection.as_deref());
        let mut query = table();
        if let Some(connection) = connection {
            query = query.filter(col("connection").eq(connection));
        }
        if let Some(queue) = given(filters.queue.as_ref()) {
            query = query.filter(col("queue").eq(queue));
        }
        let per_page = per_page(filters.per_page);
        let paged = match given(filters.cursor.as_ref()) {
            Some(cursor) => {
                let Ok(cursor) = cursor.parse::<i64>() else {
                    return Err(invalid(
                        "the cursor isn't a failed job's `id`; start from the first page".into(),
                    ));
                };
                query.clone().filter(col("id").lt(cursor))
            }
            None => query.clone(),
        };
        let mut rows: Vec<FailedRow> = paged
            .select(FAILED_COLUMNS)
            .order_by(col("id").desc())
            .limit(u64::from(per_page) + 1)
            .get()
            .await?;
        let next_cursor = more(&mut rows, per_page).map(|last| last.id.to_string());
        let total = bounded_count(query, store.connection.as_deref()).await?;

        let read_at = self.now();
        let policy = Self::policy();
        let items = rows
            .iter()
            .map(|row| {
                let provenance = derive::provenance(
                    Source::QueueStore,
                    "queue.failed".into(),
                    store.connection.clone(),
                    Some(store.table.clone()),
                    Some(format!("id={}", row.id)),
                    read_at,
                );
                derive::failed_job(row, &policy, provenance)
            })
            .collect();

        Ok(FailedJobs {
            filters: filters.clone(),
            page: Known::value(Paginated {
                items,
                per_page,
                next_cursor,
                total,
                bounds: Vec::new(),
            }),
            cloud,
            actions,
        })
    }

    /// One failed job by its row's `id`. `None` when the application keeps no failed jobs, or the
    /// table has no such row: `queue:retry`, `queue:forget` and `queue:prune-failed` remove rows.
    pub async fn failed_job(&self, id: i64) -> laravel::Result<Option<FailedJob>> {
        let config = laravel::config();
        let FailedJobStore::Database(store) = &config.queue.failed else {
            return Ok(None);
        };
        let row: Option<FailedRow> =
            on(db::table(store.table.as_str()), store.connection.as_deref())
                .filter(col("id").eq(id))
                .select(FAILED_COLUMNS)
                .first()
                .await?;

        Ok(row.map(|row| {
            let provenance = derive::provenance(
                Source::QueueStore,
                "queue.failed".into(),
                store.connection.clone(),
                Some(store.table.clone()),
                Some(format!("id={}", row.id)),
                self.now(),
            );
            derive::failed_job(&row, &Self::policy(), provenance)
        }))
    }

    /// Batches newest first. Batch IDs are time-ordered, so the cursor is the last ID shown.
    pub async fn batches(
        &self,
        filters: &BatchFilters,
    ) -> laravel::Result<Paginated<BatchSummary>> {
        let config = laravel::config();
        let tables = &config.queue.batches;
        let query = on(
            db::table(tables.table.as_str()),
            tables.connection.as_deref(),
        );
        let per_page = per_page(filters.per_page);
        let paged = match given(filters.cursor.as_ref()) {
            Some(cursor) => {
                let Ok(after) = cursor.parse::<BatchId>() else {
                    return Err(invalid(
                        "the cursor isn't a batch's ID; start from the first page".into(),
                    ));
                };
                query.clone().filter(col("id").lt(after.to_string()))
            }
            None => query.clone(),
        };
        let mut rows: Vec<BatchRow> = paged
            .select(BATCH_COLUMNS)
            .order_by(col("id").desc())
            .limit(u64::from(per_page) + 1)
            .get()
            .await?;
        let next_cursor = more(&mut rows, per_page).map(|last| last.id.clone());
        let total = bounded_count(query, tables.connection.as_deref()).await?;
        let read_at = self.now();

        Ok(Paginated {
            items: rows
                .iter()
                .map(|row| derive::batch_summary(row, batch_provenance(&row.id, read_at)))
                .collect(),
            per_page,
            next_cursor,
            total,
            bounds: Vec::new(),
        })
    }

    /// One batch with its members, checked against `laravel::queue::find_batch` and against its
    /// member rows. `None` when no batch has the ID.
    pub async fn batch(&self, id: &str) -> laravel::Result<Option<BatchDetail>> {
        let Ok(batch_id) = id.trim().parse::<BatchId>() else {
            return Ok(None);
        };
        let id = batch_id.to_string();

        let Some((mut summary, mut by_status)) = self.batch_counts(&id).await? else {
            return Ok(None);
        };
        let mut found = Self::runtime_batch(batch_id).await;
        let mut agreement = derive::batch_agreement(&summary, &found);
        let mut members = derive::members_agreement(&summary, &by_status);
        // A worker may settle a member between the reads, so read an unfinished batch once more.
        if summary.state == BatchState::InProgress
            && (agreement.outcome == CheckOutcome::Fail || members.outcome == CheckOutcome::Fail)
            && let Some(again) = self.batch_counts(&id).await?
        {
            (summary, by_status) = again;
            found = Self::runtime_batch(batch_id).await;
            agreement = derive::batch_agreement(&summary, &found);
            members = derive::members_agreement(&summary, &by_status);
            for check in [&mut agreement, &mut members] {
                if check.outcome == CheckOutcome::Pass {
                    check.detail.push_str(
                        " (The first read differed while the batch ran, so Spinto read it again.)",
                    );
                }
            }
        }

        let config = laravel::config();
        let tables = &config.queue.batches;
        let listed: Vec<(String, String)> = on(
            db::table(tables.jobs_table.as_str()),
            tables.connection.as_deref(),
        )
        .filter(col("batch_id").eq(id.as_str()))
        .select(["job_id", "status"])
        .order_by("job_id")
        .limit(MAX_MEMBERS)
        .get()
        .await?;
        let rows: u64 = by_status.values().sum();
        let mut evidence = vec![agreement, members];
        if rows > MAX_MEMBERS {
            evidence.push(EvidenceCheck {
                id: "member-limit".into(),
                label: "Member limit".into(),
                outcome: CheckOutcome::Blocked,
                detail: format!(
                    "The batch has {rows} members; Spinto lists the first {MAX_MEMBERS} and counts them all."
                ),
                source: Source::QueueStore,
            });
        }

        Ok(Some(BatchDetail {
            actions: derive::batch_actions(&summary),
            batch: summary,
            members: listed
                .into_iter()
                .map(|(job_id, status)| derive::member(job_id, status))
                .collect(),
            members_by_status: by_status,
            evidence,
        }))
    }

    /// A batch's row and its member rows counted by status.
    async fn batch_counts(
        &self,
        id: &str,
    ) -> laravel::Result<Option<(BatchSummary, BTreeMap<String, u64>)>> {
        let config = laravel::config();
        let tables = &config.queue.batches;
        let row: Option<BatchRow> = on(
            db::table(tables.table.as_str()),
            tables.connection.as_deref(),
        )
        .filter(col("id").eq(id))
        .select(BATCH_COLUMNS)
        .first()
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let counted: Vec<(String, i64)> = on(
            db::table(tables.jobs_table.as_str()),
            tables.connection.as_deref(),
        )
        .filter(col("batch_id").eq(id))
        .select(("status", col("*").count().alias("members")))
        .group_by(["status"])
        .limit(100)
        .get()
        .await?;
        let by_status = counted
            .into_iter()
            .map(|(status, members)| (status, u64::try_from(members).unwrap_or(0)))
            .collect();

        Ok(Some((
            derive::batch_summary(&row, batch_provenance(id, self.now())),
            by_status,
        )))
    }

    /// What this deployment can report about queues and jobs. Never fails: a check that can't run
    /// says so in its record. It asks no queue driver, so one that's down can't hold it up: how a
    /// driver counts comes from its kind, and from its last answer when a read of the queues got one.
    pub async fn capabilities(&self) -> QueueCapabilities {
        let remembered = probes::of_application().await;
        let sizes = own_queues()
            .iter()
            .map(|target| derive::size_support(target, &remembered.remembered(target)))
            .collect();

        let config = laravel::config();
        let settings = config.get::<SpintoConfig>();
        let cloud_url = settings.and_then(|settings| settings.cloud_url.as_deref());
        let cloud_connection = config
            .queue
            .connections
            .values()
            .any(|connection| connection.driver() == CLOUD_DRIVER);

        let failed_jobs = match &config.queue.failed {
            FailedJobStore::Database(store) => Known::value(
                tables(
                    store.connection.as_deref(),
                    &[(store.table.as_str(), &FAILED_COLUMNS[..])],
                )
                .await,
            ),
            _ => Known::unsupported(
                "the application doesn't keep failed jobs: `config.queue.failed` is `FailedJobs::Discard`",
            ),
        };
        let batches = &config.queue.batches;
        let batches = Known::value(
            tables(
                batches.connection.as_deref(),
                &[
                    (batches.table.as_str(), &BATCH_COLUMNS[..]),
                    (batches.jobs_table.as_str(), &MEMBER_COLUMNS[..]),
                ],
            )
            .await,
        );
        let observations = tables(None, &OBSERVATION_TABLES).await;
        // Job history comes from the first table. Another one's columns don't take it away: the
        // schema check names them.
        let (history, columns) = OBSERVATION_TABLES[0];
        let lacks = observations
            .schema
            .missing
            .iter()
            .filter(|column| {
                column
                    .split_once('.')
                    .is_some_and(|(table, _)| table == history)
            })
            .count();
        let job_history = match observations.schema.outcome {
            CheckOutcome::Pass => Known::value(observations),
            CheckOutcome::Fail if lacks == 0 => Known::value(observations),
            CheckOutcome::Fail if lacks < columns.len() => Known::unsupported(format!(
                "Spinto's own table lacks columns this version reads: {}. Run the application's `migrate`, and if that changes nothing, the table is another version's",
                observations.schema.missing.join(", ")
            )),
            CheckOutcome::Fail => Known::unsupported(format!(
                "Spinto's observations table `{OBSERVATIONS_TABLE}` doesn't exist, so no job attempts were recorded. Nothing survives a finished job on any driver, so job history starts when Spinto's observer is installed and migrated"
            )),
            _ => Known::unknown(observations.schema.detail),
        };

        QueueCapabilities {
            sizes,
            failed_jobs,
            cloud_failed_jobs: if cloud_connection {
                Known::value(derive::cloud_link(cloud_url, "Queues, then Failed jobs"))
            } else {
                Known::unsupported(
                    "the application has no `cloud` queue connection, whose failed jobs Laravel Cloud keeps",
                )
            },
            batches,
            job_history,
            tracing: self.tracing(),
            platform: self.platform("The environment's queues, logs and workers"),
        }
    }

    /// Where the application runs, from its configuration alone. On Laravel Cloud, `cloud` links to
    /// `SPINTO_CLOUD_URL`, or Cloud's front page, with `label` saying where to go from there.
    pub fn platform(&self, label: &str) -> Platform {
        let config = laravel::config();
        let cloud_url = config
            .get::<SpintoConfig>()
            .and_then(|settings| settings.cloud_url.as_deref());
        let cloud_connection = config
            .queue
            .connections
            .values()
            .any(|connection| connection.driver() == CLOUD_DRIVER);

        derive::platform(
            config.app.laravel_cloud,
            cloud_connection,
            derive::cloud_link(cloud_url, label),
        )
    }

    /// Whether the application exports traces, from the variable that configures its exporter.
    pub fn tracing(&self) -> Known<String> {
        derive::tracing(
            laravel::config()
                .get::<SpintoConfig>()
                .and_then(|settings| settings.trace_exporter.as_deref()),
        )
    }
}

/// Each configured connection with its own queue.
fn own_queues() -> Vec<QueueTarget> {
    let config = laravel::config();

    config
        .queue
        .connections
        .iter()
        .map(|(name, connection)| QueueTarget {
            connection: name.clone(),
            driver: connection.driver().to_owned(),
            queue: connection.queue().to_owned(),
            is_default: *name == config.queue.default,
        })
        .collect()
}

/// A named queue on a configured connection.
fn target(connection: &str, queue: &str) -> laravel::Result<QueueTarget> {
    let config = laravel::config();
    let Some(configured) = config.queue.connections.get(connection) else {
        return Err(invalid(format!(
            "the queue connection `{connection}` isn't defined in `config.queue`"
        )));
    };

    Ok(QueueTarget {
        connection: connection.to_owned(),
        driver: configured.driver().to_owned(),
        queue: queue.to_owned(),
        is_default: connection == config.queue.default,
    })
}

fn batch_provenance(id: &str, read_at: Timestamp) -> crate::contracts::Provenance {
    let config = laravel::config();
    let tables = &config.queue.batches;

    derive::provenance(
        Source::QueueStore,
        "queue.batches".into(),
        tables.connection.clone(),
        Some(tables.table.clone()),
        Some(format!("id={id}")),
        read_at,
    )
}

/// A filter the caller gave, trimmed, or `None` for an empty one.
fn given(value: Option<&String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn per_page(asked: Option<u32>) -> u32 {
    asked.unwrap_or(DEFAULT_PER_PAGE).clamp(1, MAX_PER_PAGE)
}

/// Keep one page of rows read with one extra, and return the page's last row when there is more.
fn more<T>(rows: &mut Vec<T>, per_page: u32) -> Option<&T> {
    if rows.len() > per_page as usize {
        rows.truncate(per_page as usize);
        rows.last()
    } else {
        None
    }
}

fn invalid(message: String) -> laravel::Error {
    laravel::Error::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        ReaderError::InvalidFilter(message),
    )
}

fn on(query: Builder, connection: Option<&str>) -> Builder {
    match connection {
        Some(connection) => query.connection(connection.to_owned()),
        None => query,
    }
}

/// How many rows a query selects, counting no further than [`COUNT_CAP`].
async fn bounded_count(query: Builder, connection: Option<&str>) -> laravel::Result<Known<u64>> {
    let limited = query.unordered().select(["id"]).limit(COUNT_CAP + 1);
    let counted = on(db::table(db::sub(limited, "bounded")), connection)
        .count()
        .await?;

    Ok(if counted <= COUNT_CAP {
        Known::value(counted)
    } else {
        Known::unknown(format!(
            "more than {COUNT_CAP} rows match; Spinto stops counting there"
        ))
    })
}

/// Whether each table exists with the columns Spinto reads, on the connection that holds them.
async fn tables(connection: Option<&str>, wanted: &[(&str, &[&str])]) -> TableSource {
    let opened = match connection {
        Some(name) => db::connection(name),
        None => db::default_connection(),
    };
    TableSource {
        connection: connection.map(str::to_owned),
        tables: wanted
            .iter()
            .map(|(table, _)| (*table).to_owned())
            .collect(),
        schema: check_tables(opened, wanted, "").await,
    }
}
