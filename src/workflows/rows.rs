//! The rows Spinto reads from the database workflow store, as plain data.
//!
//! The reader fills these from the store's tables, or from `laravel::workflow::find` when the
//! store can't be read directly. [`derive`](super::derive) turns them into `spinto.v1` records.
//! Every timestamp is UTC: the store writes `timestamp without time zone` columns in UTC.

use std::collections::BTreeMap;

use laravel::time::Timestamp;

use super::redaction::Names;
use crate::contracts::Source;
use crate::contracts::evidence::ReadBound;

/// A `workflow_runs` row, without the payload columns (`input`, `context`, `output`), which only
/// the run detail reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRow {
    pub id: String,
    pub workflow: String,
    /// The queue connection the run's jobs use.
    pub connection: String,
    pub queue: String,
    pub status: String,
    /// The error a failed run failed with, or the reason a cancelled run was cancelled.
    pub error: Option<String>,
    pub wake_at: Option<Timestamp>,
    /// When the worker holding the run loses its lease. Set only while a worker advances the run.
    pub leased_until: Option<Timestamp>,
    pub created_at: Timestamp,
    pub finished_at: Option<Timestamp>,
    pub purge_data: bool,
    /// Whether a resume delivered the value the run waits for and no worker has read it yet: one of
    /// the run's `workflow_waits` rows has both `number` and `resumed_at` set. `None` when the waits
    /// table wasn't read.
    pub resumed: Option<bool>,
    /// What was left out of the run's journal. `None` when the rows with it are the whole journal.
    pub cut: Option<JournalCut>,
}

/// A journal longer than what was read of it. The rows that were read are its newest. The counts
/// and times are over the whole journal, so what they say stays true of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalCut {
    /// How many entries the journal has.
    pub entries: u64,
    /// How many of them, the newest, were read.
    pub read: u64,
    /// Whether an entry that wasn't read is pending, so it may be where an unfinished run stands.
    pub pending_unread: bool,
    pub last_started_at: Option<Timestamp>,
    pub last_finished_at: Option<Timestamp>,
    /// The entries that weren't read, without their outputs and errors, in journal order. `None` when
    /// there are too many of them. With them, where the run stands comes from its whole journal.
    pub earlier: Option<Vec<StepRow>>,
}

impl JournalCut {
    /// How many entries weren't read.
    pub fn unread(&self) -> u64 {
        self.entries.saturating_sub(self.read)
    }
}

/// A run's payload columns. `input` and `context` are `None` when the source doesn't return them,
/// as the runtime API doesn't; `output` is `None` when the run has none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RunPayloads {
    pub input: Option<String>,
    pub context: Option<String>,
    pub output: Option<String>,
}

/// A `workflow_steps` row: one journal entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepRow {
    /// The row's key. Rows are inserted when the run first records the entry, so ordering by it
    /// gives the journal order.
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub status: String,
    pub tries: i64,
    pub output: Option<String>,
    pub error: Option<String>,
    pub wake_at: Option<Timestamp>,
    pub started_at: Timestamp,
    pub finished_at: Option<Timestamp>,
    /// Whether `output` was read. Run lists don't read outputs, and the runtime API doesn't return
    /// them.
    pub output_read: bool,
    /// Whether a wait timed out, when the source says so directly, as the runtime API does.
    pub timed_out: Option<bool>,
}

impl StepRow {
    /// The entry without what it returned or failed with.
    pub(super) fn head(&self) -> Self {
        Self {
            output: None,
            error: None,
            output_read: false,
            kind: self.kind.clone(),
            name: self.name.clone(),
            status: self.status.clone(),
            ..*self
        }
    }
}

/// A `workflow_waits` row: a token the run owns. The store deletes it when the run ends.
#[derive(Debug, Clone, PartialEq, Eq, laravel::db::FromRow)]
pub struct WaitRow {
    pub token: String,
    /// The value number the run waits for now, or `None` when it owns the token without waiting.
    pub number: Option<i64>,
    /// When a resume gave the run the value it waits for. Cleared once the run reads it.
    pub resumed_at: Option<Timestamp>,
}

/// A `workflow_resumes` row, without its value. The store deletes them when the run completes or
/// is cancelled, and keeps them for a failed run so `workflow:retry` can replay its waits.
#[derive(Debug, Clone, PartialEq, Eq, laravel::db::FromRow)]
pub struct ResumeRow {
    pub token: String,
    pub number: i64,
    pub created_at: Timestamp,
}

/// Everything the run detail reads for one run.
#[derive(Debug, Clone, PartialEq)]
pub struct RunRecord {
    pub run: RunRow,
    pub payloads: RunPayloads,
    pub steps: Vec<StepRow>,
    pub attributes: BTreeMap<String, String>,
    /// `None` when the waits table couldn't be read.
    pub waits: Option<Vec<WaitRow>>,
    /// `None` when the resumes table couldn't be read.
    pub resumes: Option<Vec<ResumeRow>>,
    /// The limits the reads above had, and what they cut.
    pub bounds: Vec<ReadBound>,
    /// The entry names and tokens above that were replaced, for everything else that names the
    /// run's entries.
    pub names: Names,
}

/// The tables of a database workflow store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tables {
    pub runs: String,
    pub steps: String,
    pub waits: String,
    pub resumes: String,
    pub attributes: String,
}

impl Default for Tables {
    fn default() -> Self {
        Self {
            runs: "workflow_runs".into(),
            steps: "workflow_steps".into(),
            waits: "workflow_waits".into(),
            resumes: "workflow_resumes".into(),
            attributes: "workflow_attributes".into(),
        }
    }
}

/// Where a read came from, for every record's provenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    /// The store's name in `config.workflow`.
    pub store: String,
    pub connection: Option<String>,
    pub tables: Tables,
    /// When the reader read the rows. Elapsed durations and "in the future" are measured from it.
    pub read_at: Timestamp,
    /// [`Source::WorkflowStore`] for table reads, [`Source::RuntimeApi`] for `workflow::find`.
    pub source: Source,
}
