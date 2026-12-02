//! A small, Filament-inspired description of admin screens: panels, navigation, resource tables,
//! columns, filters, widgets and actions. Handlers describe a screen with these, and the frontend's
//! generic components render any of them. It is deliberately small: enough for Spinto's screens,
//! shaped so a fuller admin toolkit could replace it without touching the workflow records.

use serde::{Deserialize, Serialize};

/// The dashboard's chrome: brand, navigation, and who is looking.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Panel {
    pub id: String,
    pub brand: String,
    /// The path the panel is mounted at, such as `/spinto`.
    pub path: String,
    pub navigation: Vec<NavigationItem>,
    pub contract_version: String,
    pub read_only: bool,
    /// The payload policy, `redacted` or `hidden`, so an export offers payloads only when they
    /// may be shown.
    pub payloads: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NavigationItem {
    pub key: String,
    pub label: String,
    pub href: String,
    /// A Heroicons name, such as `queue-list`.
    pub icon: String,
    pub badge: Option<NavigationBadge>,
    /// The section the item is listed under, such as `Workflows`, as Filament's navigation groups
    /// do. Items in the same group are adjacent; `None` lists the item on its own.
    pub group: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NavigationBadge {
    pub count: u64,
    /// A status tone, such as `danger` for failures.
    pub tone: Tone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tone {
    Neutral,
    Info,
    Success,
    Warning,
    Danger,
}

/// A resource's table: which columns and filters it has. Rows travel separately, as contracts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    pub resource: String,
    pub columns: Vec<Column>,
    pub filters: Vec<Filter>,
    pub empty_state: EmptyState,
    /// The column a row links to its record by, such as `id`.
    pub record_key: String,
    /// The URL pattern of a record, with `{key}` standing in for the record key.
    pub record_url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    /// The field of the row it shows, as a dot path into the row contract.
    pub key: String,
    pub label: String,
    pub kind: ColumnKind,
    /// Hide below this viewport: `sm`, `md` or `lg`. `stacked` gives the column no header of its own in a table: its
    /// value is a second line in another of the row's cells. A card still lists it.
    pub hidden_below: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ColumnKind {
    Text,
    /// Identifiers: monospaced, shortened, copyable.
    Identifier,
    Status,
    Timestamp,
    Duration,
    Entry,
    Count,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    /// The query string key, such as `status`.
    pub key: String,
    pub label: String,
    pub kind: FilterKind,
    pub options: Vec<FilterOption>,
    pub value: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FilterKind {
    Select,
    Search,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterOption {
    pub value: String,
    pub label: String,
    pub count: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmptyState {
    pub heading: String,
    pub body: String,
}

/// A number on the overview, with what it counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatWidget {
    pub key: String,
    pub label: String,
    pub value: Option<u64>,
    /// What exactly the number counts, shown on hover and in the docs.
    pub counts: String,
    pub tone: Tone,
    pub href: Option<String>,
}

/// Something an operator could do. At launch every action is read-only or disabled with a reason.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    pub key: String,
    pub label: String,
    pub enabled: bool,
    pub disabled_reason: Option<String>,
    /// The CLI command that does the same, such as `laravel workflow:retry <id>`.
    pub cli_equivalent: Option<String>,
}
