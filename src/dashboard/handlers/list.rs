//! What the dashboard's pages share: the query string the list pages read, the tables and filters
//! they describe, and how a failed read reaches the page as a callout instead of an error page.

use serde::Serialize;

use crate::config::SpintoConfig;
use crate::contracts::RunFilters;
use crate::contracts::admin::{
    Column, ColumnKind, EmptyState, Filter, FilterKind, FilterOption, Table,
};
use crate::observations::COARSE;
use crate::workflows::ReaderError;

/// The time ranges the overview and the list pages offer, with their short and long labels.
pub const RANGES: [(&str, &str, &str); 5] = [
    ("1h", "1h", "Last hour"),
    ("24h", "24h", "Last 24 hours"),
    ("7d", "7d", "Last 7 days"),
    ("30d", "30d", "Last 30 days"),
    ("all", "All", "All time"),
];

/// The run statuses the runtime saves, as the status filter offers them.
const STATUSES: [(&str, &str); 6] = [
    ("pending", "Pending"),
    ("running", "Running"),
    ("waiting", "Waiting"),
    ("completed", "Completed"),
    ("failed", "Failed"),
    ("cancelled", "Cancelled"),
];

const DEFAULT_PER_PAGE: u32 = 25;

/// A list page's query string. Every field is lenient: a missing, blank or unknown value is
/// ignored rather than answered with `400 Bad Request`, so an old bookmark still opens.
#[laravel::query]
pub struct ListQuery {
    pub status: Option<String>,
    pub workflow: Option<String>,
    pub search: Option<String>,
    pub attribute: Option<String>,
    pub range: Option<String>,
    pub cursor: Option<String>,
    pub per_page: Option<u32>,
}

impl ListQuery {
    /// The filters to read the store with: known statuses and ranges only, trimmed text, and a
    /// page size between 10 and 100.
    pub fn filters(self) -> RunFilters {
        RunFilters {
            status: text(self.status)
                .filter(|status| STATUSES.iter().any(|(value, _)| value == status)),
            workflow: text(self.workflow),
            search: text(self.search),
            attribute: text(self.attribute).filter(|attribute| attribute.contains('=')),
            range: range(self.range).filter(|range| range != "all"),
            cursor: text(self.cursor),
            per_page: Some(self.per_page.unwrap_or(DEFAULT_PER_PAGE).clamp(10, 100)),
        }
    }
}

/// A known range, or `None`.
pub fn range(value: Option<String>) -> Option<String> {
    text(value).filter(|range| RANGES.iter().any(|(value, _, _)| value == range))
}

fn text(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// The settings every page reads, and the path its links start with.
pub fn settings() -> (SpintoConfig, String) {
    let settings = laravel::config().section::<SpintoConfig>().clone();
    let base = settings.path.trim_end_matches('/').to_owned();

    (settings, base)
}

/// A read from the store, for the page: its value, or why it failed. A failed read renders as a
/// callout in place of what it would have shown, so the rest of the page, its navigation
/// included, still works.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Outcome<T> {
    Ok { value: T },
    Error { error: ReadError },
}

/// Why a read failed, in Spinto's own words. The store's or the driver's error text can name
/// hosts, users, tables or values, so it goes to the application's log and never to the browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadError {
    /// `listingUnsupported`, `storeMissing`, `schema`, `invalidFilter`, or `storeError` for any
    /// other failure, such as the database driver's.
    pub kind: &'static str,
    pub title: String,
    pub hint: String,
    /// The columns a `schema` problem found missing.
    pub missing: Vec<String>,
}

impl<T> Outcome<T> {
    /// `what` names what was being read, such as `failed runs`.
    pub fn of(what: &str, result: laravel::Result<T>) -> Self {
        match result {
            Ok(value) => Self::Ok { value },
            Err(error) => Self::Error {
                error: ReadError::new(what, &error),
            },
        }
    }
}

impl<T> Outcome<T> {
    /// A read of the queue's own tables, such as `failed_jobs`: its value, or why it failed, in
    /// words about those tables rather than the workflow store's.
    pub fn of_queue(what: &str, result: laravel::Result<T>) -> Self {
        match result {
            Ok(value) => Self::Ok { value },
            Err(error) => Self::Error {
                error: ReadError::queue(what, &error),
            },
        }
    }
}

impl<T> Outcome<T> {
    /// A read of Spinto's own observation tables: its value, or why it failed, in words about
    /// those tables. A refused filter reads as it does for runs.
    pub fn of_observations(what: &str, result: laravel::Result<T>) -> Self {
        match result {
            Ok(value) => Self::Ok { value },
            Err(error) => Self::Error {
                error: ReadError::observations(what, &error),
            },
        }
    }
}

impl ReadError {
    /// Why a read of Spinto's observation tables failed. The reader logged the cause.
    pub fn observations(what: &str, error: &laravel::Error) -> Self {
        if let Some(ReaderError::InvalidFilter(why)) = error.downcast_ref() {
            if why == COARSE {
                return Self {
                    title: "Spinto can't open this page of the list".to_owned(),
                    hint: format!("It can't go on from here: {COARSE}."),
                    ..Self::new(what, error)
                };
            }

            return Self {
                hint: "Change the filter or clear it. Time ranges are 1h, 24h, 7d, 30d and all. A \
                       link to a later page of this list from before Spinto was upgraded doesn't \
                       work any more: open the list again from its first page."
                    .to_owned(),
                ..Self::new(what, error)
            };
        }
        if error
            .downcast_ref::<crate::observations::Unreadable>()
            .is_none()
        {
            return Self::new(what, error);
        }

        Self {
            kind: "storeError",
            title: format!("Spinto couldn't read {what}"),
            hint: "Spinto records job attempts, workers and step tries in its own tables, \
                   spinto_observations and spinto_worker_sightings, which the application's \
                   `migrate` creates. Run it if they are missing; the Environment page names a \
                   missing column, and the application's log has the error. This page tries again \
                   on its own."
                .to_owned(),
            missing: Vec::new(),
        }
    }

    /// Why a read of the queue's tables failed. A filter Spinto refused reads as it does for runs;
    /// any other failure is the database's, whose text goes to the log only.
    pub fn queue(what: &str, error: &laravel::Error) -> Self {
        match error.downcast_ref::<ReaderError>() {
            // The reader's text echoes the query string, so it stays out of the props.
            Some(ReaderError::InvalidFilter(_)) => {
                return Self {
                    kind: "invalidFilter",
                    title: "Spinto can't use this filter".to_owned(),
                    hint: "Change the filter or clear it. A page cursor is the last ID the page \
                           before it showed; the list's own links set it."
                        .to_owned(),
                    missing: Vec::new(),
                };
            }
            Some(_) => return Self::new(what, error),
            None => {}
        }

        let title = format!("Spinto couldn't read {what}");
        tracing::warn!(target: "spinto", kind = "storeError", error = %error, "{title}");

        Self {
            kind: "storeError",
            title,
            hint: "Spinto reads the queue's tables, such as failed_jobs and job_batches, through the \
                   connection config.queue names for them. Check that the database is reachable and \
                   migrated; the application's log has the error. This page tries again on its own."
                .to_owned(),
            missing: Vec::new(),
        }
    }

    /// What went wrong and what to do about it, from the reader's own errors where it gave one.
    /// The whole error goes to the log with `tracing::warn`.
    pub fn new(what: &str, error: &laravel::Error) -> Self {
        let mut missing = Vec::new();
        let (kind, title, hint) = match error.downcast_ref::<ReaderError>() {
            Some(ReaderError::ListingUnsupported { store, driver }) => (
                "listingUnsupported",
                format!("Spinto can't list {what} from this workflow store"),
                format!(
                    "Listing, counting and searching runs needs a database workflow store. The default \
                     store, `{store}`, uses the `{driver}` driver, which only finds one run at a time. \
                     Make a database store the default in `config.workflow` to use this page; a run's \
                     own page still opens by its ID."
                ),
            ),
            Some(ReaderError::StoreMissing { store }) => (
                "storeMissing",
                "The default workflow store isn't defined".to_owned(),
                format!(
                    "`config.workflow.default` names the store `{store}`, but `config.workflow.stores` \
                     doesn't define it. Define the store, or name one that exists."
                ),
            ),
            Some(ReaderError::Schema { missing: columns }) => {
                missing.clone_from(columns);

                (
                    "schema",
                    "The workflow tables are missing what Spinto reads".to_owned(),
                    "Spinto reads the workflow store's tables and expects the columns the workflow \
                     migrations create. Run the application's migrations, then reload."
                        .to_owned(),
                )
            }
            Some(ReaderError::InvalidFilter(_)) => (
                "invalidFilter",
                "Spinto can't use this filter".to_owned(),
                "Change the filter or clear it. Time ranges are 1h, 24h, 7d, 30d and all, and an \
                 attribute filter reads name=value."
                    .to_owned(),
            ),
            None => (
                "storeError",
                format!("Spinto couldn't read {what} from the workflow store"),
                "Spinto reads the workflow tables through the application's database connection. \
                 Check that the database is reachable; the application's log has the error. This \
                 page tries again on its own."
                    .to_owned(),
            ),
        };

        tracing::warn!(target: "spinto", kind, error = %error, "{title}");

        Self {
            kind,
            title,
            hint,
            missing,
        }
    }
}

pub fn column(key: &str, label: &str, kind: ColumnKind, hidden_below: Option<&str>) -> Column {
    Column {
        key: key.into(),
        label: label.into(),
        kind,
        hidden_below: hidden_below.map(Into::into),
    }
}

/// A table of runs that links each row to its run's page.
pub fn runs_table(
    resource: &str,
    base: &str,
    columns: Vec<Column>,
    filters: Vec<Filter>,
    empty: (&str, &str),
) -> Table {
    Table {
        resource: resource.into(),
        columns,
        filters,
        empty_state: EmptyState {
            heading: empty.0.into(),
            body: empty.1.into(),
        },
        record_key: "id".into(),
        record_url: format!("{base}/runs/{{key}}"),
    }
}

pub fn status_filter(filters: &RunFilters) -> Filter {
    Filter {
        key: "status".into(),
        label: "Status".into(),
        kind: FilterKind::Select,
        options: STATUSES
            .iter()
            .map(|(value, label)| option(value, label))
            .collect(),
        value: filters.status.clone(),
    }
}

/// The workflow filter, offering the workflow names the store has runs of.
pub fn workflow_filter(filters: &RunFilters, workflows: &[String]) -> Filter {
    Filter {
        key: "workflow".into(),
        label: "Workflow".into(),
        kind: FilterKind::Select,
        options: workflows.iter().map(|name| option(name, name)).collect(),
        value: filters.workflow.clone(),
    }
}

pub fn search_filter(filters: &RunFilters) -> Filter {
    Filter {
        key: "search".into(),
        label: "Search".into(),
        kind: FilterKind::Search,
        options: Vec::new(),
        value: filters.search.clone(),
    }
}

/// The created-at range filter. "All time" is the filter's empty value, so it isn't an option.
pub fn range_filter(filters: &RunFilters) -> Filter {
    Filter {
        key: "range".into(),
        label: "Created".into(),
        kind: FilterKind::Select,
        options: RANGES
            .iter()
            .filter(|(value, _, _)| *value != "all")
            .map(|(value, _, label)| option(value, label))
            .collect(),
        value: filters.range.clone(),
    }
}

/// The overview's range choices, with their short labels.
pub fn range_options() -> Vec<FilterOption> {
    RANGES
        .iter()
        .map(|(value, short, _)| option(value, short))
        .collect()
}

fn option(value: &str, label: &str) -> FilterOption {
    FilterOption {
        value: value.into(),
        label: label.into(),
        count: None,
    }
}

/// The workflow names to offer in a workflow filter. A failed read offers none; the page's own
/// read reports the failure.
pub async fn workflow_names(reader: &crate::workflows::Reader) -> Vec<String> {
    match reader.definitions().await {
        Ok(definitions) => definitions
            .into_iter()
            .map(|definition| definition.name)
            .collect(),
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query() -> ListQuery {
        ListQuery {
            status: None,
            workflow: None,
            search: None,
            attribute: None,
            range: None,
            cursor: None,
            per_page: None,
        }
    }

    #[test]
    fn filters_drop_unknown_and_blank_values() {
        let filters = ListQuery {
            status: Some("exploded".into()),
            workflow: Some("  ".into()),
            search: Some(" 01a2 ".into()),
            attribute: Some("no-equals".into()),
            range: Some("all".into()),
            per_page: Some(5000),
            ..query()
        }
        .filters();

        assert_eq!(filters.status, None);
        assert_eq!(filters.workflow, None);
        assert_eq!(filters.search.as_deref(), Some("01a2"));
        assert_eq!(filters.attribute, None);
        assert_eq!(filters.range, None);
        assert_eq!(filters.per_page, Some(100));
    }

    #[test]
    fn filters_keep_known_values() {
        let filters = ListQuery {
            status: Some("failed".into()),
            range: Some("7d".into()),
            attribute: Some("customer=42".into()),
            ..query()
        }
        .filters();

        assert_eq!(filters.status.as_deref(), Some("failed"));
        assert_eq!(filters.range.as_deref(), Some("7d"));
        assert_eq!(filters.attribute.as_deref(), Some("customer=42"));
        assert_eq!(filters.per_page, Some(DEFAULT_PER_PAGE));
    }

    #[test]
    fn a_failed_read_becomes_a_callout_without_the_drivers_text() {
        let driver = "error connecting to server at \"10.0.0.5\", port 5432: password authentication \
                      failed for user \"spinto_reader\"";
        let outcome: Outcome<u32> = Outcome::of("runs", Err(laravel::Error::msg(driver)));
        let json = serde_json::to_value(outcome).unwrap();

        assert_eq!(json["state"], "error");
        assert_eq!(json["error"]["kind"], "storeError");
        assert_eq!(
            json["error"]["title"],
            "Spinto couldn't read runs from the workflow store"
        );
        assert!(json["error"].get("message").is_none());

        let props = json.to_string();

        for secret in [
            "10.0.0.5",
            "5432",
            "spinto_reader",
            "password authentication",
        ] {
            assert!(
                !props.contains(secret),
                "{secret:?} reached the props: {props}"
            );
        }
    }

    #[test]
    fn a_reader_error_says_what_to_do() {
        let error: laravel::Error = laravel::Error::new(
            laravel::http::StatusCode::NOT_IMPLEMENTED,
            ReaderError::ListingUnsupported {
                store: "memory".into(),
                driver: "memory".into(),
            },
        );
        let read = ReadError::new("runs", &error);

        assert_eq!(read.kind, "listingUnsupported");
        assert_eq!(
            read.title,
            "Spinto can't list runs from this workflow store"
        );
        assert!(read.hint.contains("`memory` driver"));

        let error = laravel::Error::new(
            laravel::http::StatusCode::SERVICE_UNAVAILABLE,
            ReaderError::Schema {
                missing: vec!["workflow_runs.wake_at".into()],
            },
        );
        let read = ReadError::new("runs", &error);

        assert_eq!(read.kind, "schema");
        assert_eq!(read.missing, vec!["workflow_runs.wake_at".to_owned()]);
    }

    #[test]
    fn a_filter_error_keeps_the_readers_text_out_of_the_props() {
        let error = laravel::Error::new(
            laravel::http::StatusCode::UNPROCESSABLE_ENTITY,
            ReaderError::InvalidFilter("the attribute filter `<script>` isn't name=value".into()),
        );
        let json = serde_json::to_string(&ReadError::new("runs", &error)).unwrap();

        assert!(json.contains("\"invalidFilter\""));
        assert!(!json.contains("<script>"), "{json}");
    }

    #[test]
    fn a_page_a_coarser_connection_cant_open_names_the_setting() {
        let refused = ReaderError::InvalidFilter(COARSE.into()).into_error();
        let read = ReadError::observations("the job attempts", &refused);

        assert!(read.hint.contains("`DB_TIME_PRECISION`"), "{}", read.hint);
        assert_eq!(read.title, "Spinto can't open this page of the list");
    }

    #[test]
    fn an_unreadable_observation_table_says_to_migrate() {
        let error = laravel::Error::new(
            laravel::http::StatusCode::SERVICE_UNAVAILABLE,
            crate::observations::Unreadable,
        );
        let json = serde_json::to_value(Outcome::<u32>::of_observations("the workers", Err(error)))
            .unwrap();

        assert_eq!(json["error"]["title"], "Spinto couldn't read the workers");
        assert!(json["error"]["hint"].as_str().unwrap().contains("migrate"));
    }

    #[test]
    fn a_refused_queue_cursor_says_what_a_cursor_is_without_echoing_it() {
        let error = laravel::Error::new(
            laravel::http::StatusCode::UNPROCESSABLE_ENTITY,
            ReaderError::InvalidFilter("the cursor `<b>zz</b>` isn't a failed job's `id`".into()),
        );
        let json = serde_json::to_string(&ReadError::queue("failed jobs", &error)).unwrap();

        assert!(json.contains("\"invalidFilter\""));
        assert!(json.contains("page cursor"));
        assert!(!json.contains("Time ranges"));
        assert!(!json.contains("<b>"), "{json}");
    }

    #[test]
    fn a_refused_job_history_cursor_says_to_start_from_the_first_page() {
        let error = laravel::Error::new(
            laravel::http::StatusCode::UNPROCESSABLE_ENTITY,
            ReaderError::InvalidFilter("the cursor isn't from this version of Spinto".into()),
        );
        let read = ReadError::observations("job attempts", &error);

        assert_eq!(read.kind, "invalidFilter");
        assert!(read.hint.contains("from its first page"), "{}", read.hint);
    }

    #[test]
    fn a_failed_queue_read_names_the_queue_tables_without_the_drivers_text() {
        let driver = "relation \"failed_jobs\" does not exist at 10.0.0.5:5432";
        let json = serde_json::to_value(Outcome::<u32>::of_queue(
            "failed jobs",
            Err(laravel::Error::msg(driver)),
        ))
        .unwrap();

        assert_eq!(json["error"]["kind"], "storeError");
        assert_eq!(json["error"]["title"], "Spinto couldn't read failed jobs");
        assert!(!json.to_string().contains("10.0.0.5"));
        assert!(!json.to_string().contains("workflow store"));
    }

    #[test]
    fn a_read_becomes_its_value() {
        let json = serde_json::to_value(Outcome::of("runs", Ok(3))).unwrap();

        assert_eq!(json, serde_json::json!({ "state": "ok", "value": 3 }));
    }
}
