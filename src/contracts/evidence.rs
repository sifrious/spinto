//! How far each record can be trusted: independent facts about one run, and what every capped read
//! left out.
//!
//! The facts never stand in for one another. A run the runtime completed can have partial evidence,
//! records that agree with the runtime, and an expected behavior that is blocked because the
//! history it needs is missing. Nothing here says more than the records behind it: a loss Spinto
//! can't count is unknown, never zero. The TypeScript mirror is `resources/js/contracts/evidence.ts`.

use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use super::{Activity, CheckOutcome, Known, RunStatus, Source};

/// Whether something holds everything it was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Completeness {
    /// Nothing is known to be missing. For Spinto's observations this can't rule out a process
    /// that never loaded Spinto, so pages say "No known gaps".
    Complete,
    /// Something is known to be missing.
    Partial,
    /// Spinto can't tell whether something is missing.
    Unknown,
}

impl Completeness {
    /// The less certain of two: partial, then unknown, then complete.
    #[must_use]
    pub const fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Partial, _) | (_, Self::Partial) => Self::Partial,
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
            _ => Self::Complete,
        }
    }
}

/// One read with a limit, a sample or a budget, and what that left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadBound {
    /// Stable, such as `journal`, `waits`, `resumes`, `observations` or `payloadBytes`.
    pub id: String,
    /// What was read, such as `Journal entries`.
    pub label: String,
    pub completeness: Completeness,
    /// The limit that applied, in the units of `returned`. `None` when nothing limited the read.
    pub limit: Option<u64>,
    pub returned: u64,
    /// How many there are, when Spinto counted them.
    pub total: Known<u64>,
    /// Where the next page starts, when the read can continue.
    pub next_cursor: Option<String>,
    /// What a sample covers, such as `the 20 newest runs of each workflow`.
    pub window: Option<String>,
    /// Why something was left out. `None` when the read is complete.
    pub reason: Option<String>,
}

impl ReadBound {
    /// A limited read that reached everything.
    pub fn complete(id: &str, label: &str, limit: u64, returned: u64) -> Self {
        Self {
            id: id.to_owned(),
            label: label.to_owned(),
            completeness: Completeness::Complete,
            limit: Some(limit),
            returned,
            total: Known::value(returned),
            next_cursor: None,
            window: None,
            reason: None,
        }
    }

    /// A read its limit cut, and why that matters.
    pub fn cut(
        id: &str,
        label: &str,
        limit: u64,
        returned: u64,
        total: Known<u64>,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            completeness: Completeness::Partial,
            total,
            reason: Some(reason.into()),
            ..Self::complete(id, label, limit, returned)
        }
    }

    /// What was asked for, such as `the newest entries`.
    #[must_use]
    pub fn window(mut self, window: impl Into<String>) -> Self {
        self.window = Some(window.into());
        self
    }

    #[must_use]
    pub fn with_cursor(mut self, cursor: Option<String>) -> Self {
        self.next_cursor = cursor;
        self
    }
}

/// One thing a run's evidence is missing, or may be missing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceGap {
    pub kind: GapKind,
    /// Partial when the loss is known, unknown when Spinto can't tell.
    pub completeness: Completeness,
    pub detail: String,
    pub source: Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GapKind {
    /// A limit cut the journal, the waits, the resumes or the observations.
    ReadLimit,
    /// A size or time budget left out part of a payload, an error or the response.
    Budget,
    /// The store deleted the run's data when it finished, or rows were pruned.
    Deleted,
    /// The payload policy hides a value something needs.
    Hidden,
    /// An optional table or Spinto's own tables couldn't be read.
    Unreadable,
    /// The records weren't read at one moment.
    MixedSnapshot,
    /// The run is older than Spinto's installation or than the retention window.
    BeforeCoverage,
    /// An observer says it dropped observations.
    ObserverLoss,
    /// An observer stopped without saying so, so its last observations may be lost.
    ObserverStopped,
    /// The runtime counted something no observer saw.
    Unobserved,
}

/// The independent facts about one run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunFacts {
    pub execution: ExecutionFact,
    pub evidence: EvidenceFact,
    pub observation: ObservationFact,
    pub reconciliation: ReconciliationFact,
    pub snapshot: SnapshotFact,
    pub behavior: BehaviorFact,
}

/// What the runtime says about the run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionFact {
    pub status: RunStatus,
    pub status_raw: String,
    pub activity: Activity,
    pub source: Source,
}

/// Whether Spinto holds everything it was asked to show about the run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceFact {
    pub completeness: Completeness,
    /// Why it isn't complete, most important first. Empty when it is.
    pub gaps: Vec<EvidenceGap>,
    /// Every limited read the run detail made, the complete ones too.
    pub bounds: Vec<ReadBound>,
}

/// What Spinto's own observer covered of the run. Separate from whether its records merged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObservationFact {
    pub availability: ObservationAvailability,
    pub completeness: Completeness,
    pub freshness: ObservationFreshness,
    /// The newest time every observer that advanced the run had written everything up to.
    pub written_through: Known<Timestamp>,
    /// Observations the observers counted as dropped while the run was alive. Unknown when a
    /// process ended before it could write its count, never zero.
    pub known_lost: Known<u64>,
    /// The observers that advanced the run.
    pub observers: Vec<ObserverCoverage>,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ObservationAvailability {
    /// Spinto observed something of the run.
    Available,
    /// Spinto's tables were read and hold nothing of the run.
    None,
    /// Spinto's tables couldn't be read.
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ObservationFreshness {
    /// The observers wrote within the last few flush intervals, or the run had ended and they
    /// wrote everything up to its end.
    Current,
    /// An observer of an unfinished run hasn't written for longer than it should.
    Stale,
    /// No observer says when it last wrote.
    Unknown,
}

/// One process's observer, over one lifetime of that process.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObserverCoverage {
    /// The observer's identity, new for every process start.
    pub observer: String,
    pub host: String,
    pub pid: u32,
    pub started_at: Timestamp,
    /// Everything it recorded before this time is written or counted as dropped.
    pub flushed_through: Known<Timestamp>,
    /// When it shut down cleanly. `NotYet` while it runs, unknown once it stopped checking in.
    pub stopped_at: Known<Timestamp>,
    pub dropped: Known<u64>,
}

/// Whether the records Spinto read agree with the runtime's own API. Agreement isn't completeness,
/// and it isn't proof that the records were read at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconciliationFact {
    pub outcome: CheckOutcome,
    pub detail: String,
}

/// Whether the run's records were read at one moment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotFact {
    pub consistency: SnapshotConsistency,
    pub read_started_at: Timestamp,
    pub read_finished_at: Timestamp,
    /// How many times Spinto read the run again because the first read disagreed.
    pub rereads: u32,
    /// Which records the snapshot covers, and which were read outside it.
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SnapshotConsistency {
    /// The store's records came from one read-only snapshot.
    Atomic,
    /// They were read one after another, between `readStartedAt` and `readFinishedAt`.
    Interval,
    /// The runtime answered, and doesn't say how it read them.
    Unknown,
}

/// The run's declared behaviors together: fail when one failed, then blocked, then not run, and
/// pass only when every one passed. `NotRun` when none is declared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorFact {
    pub outcome: CheckOutcome,
    pub declared: u32,
    pub passed: u32,
    pub failed: u32,
    pub blocked: u32,
    pub not_run: u32,
    /// What was evaluated, or why nothing was.
    pub detail: String,
}

#[cfg(test)]
mod tests {
    use super::Completeness::{self, Complete, Partial, Unknown};

    #[test]
    fn the_least_certain_completeness_wins() {
        assert_eq!(Complete.and(Complete), Complete);
        assert_eq!(Complete.and(Unknown), Unknown);
        assert_eq!(Unknown.and(Partial), Partial);
        assert_eq!(Partial.and(Complete), Partial);
        assert_eq!(
            serde_json::to_string(&Completeness::Unknown).unwrap(),
            "\"unknown\""
        );
    }
}
