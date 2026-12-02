//! The independent facts about a run (R100), from the records the run detail was built from. The
//! reader fills in what only it knows: whether the runtime agrees, when it finished reading, what
//! the observer covered and how the declared behaviors did.

use laravel::time::Timestamp;

use super::derive::is_purged;
use super::rows::{RunRecord, Scope};
use crate::contracts::evidence::{
    BehaviorFact, Completeness, EvidenceFact, EvidenceGap, ExecutionFact, GapKind,
    ObservationAvailability, ObservationFact, ObservationFreshness, ReadBound, ReconciliationFact,
    RunFacts, SnapshotConsistency, SnapshotFact,
};
use crate::contracts::{CheckOutcome, EvidenceCheck, Known, RunStatus, Source};

/// Why a read without its behaviors has no outcome for them.
const NOT_EVALUATED: &str = "This read doesn't evaluate declared behaviors.";

impl EvidenceFact {
    /// Adds a bound, and the gap it left when it cut something.
    pub(crate) fn bound(&mut self, bound: ReadBound, source: Source) {
        if let Some(reason) = &bound.reason {
            self.gap(EvidenceGap {
                kind: GapKind::ReadLimit,
                completeness: bound.completeness,
                detail: format!("{}: {reason}", bound.label),
                source,
            });
        }
        self.bounds.push(bound);
    }

    pub(crate) fn gap(&mut self, gap: EvidenceGap) {
        self.completeness = self.completeness.and(gap.completeness);
        self.gaps.push(gap);
    }

    /// The first gap that hides whole records: something missing that the records left can't show.
    /// Deleted values, and the ones the runtime's API doesn't return, say so where they would be.
    pub(crate) fn missing_records(&self) -> Option<&EvidenceGap> {
        self.gaps.iter().find(|gap| {
            gap.kind == GapKind::ReadLimit
                || (gap.kind == GapKind::Unreadable && gap.completeness == Completeness::Unknown)
        })
    }
}

/// A gap for a table that couldn't be read. The cause is in the application's log.
pub(crate) fn unreadable(what: &str, then: &str, source: Source) -> EvidenceGap {
    EvidenceGap {
        kind: GapKind::Unreadable,
        completeness: Completeness::Unknown,
        detail: format!("Spinto couldn't read {what}; the application's log has the cause. {then}"),
        source,
    }
}

/// The facts the run's own records give.
pub(super) fn of_record(record: &RunRecord, scope: &Scope) -> RunFacts {
    let run = &record.run;
    let from_store = scope.source == Source::WorkflowStore;
    let mut evidence = EvidenceFact {
        completeness: Completeness::Complete,
        gaps: Vec::new(),
        bounds: Vec::new(),
    };
    for bound in &record.bounds {
        evidence.bound(bound.clone(), scope.source);
    }
    if from_store && record.waits.is_none() {
        evidence.gap(unreadable(
            &format!("`{}`", scope.tables.waits),
            "A waiting run may already have the value it waits for, and tokens it claimed without waiting on them aren't listed.",
            scope.source,
        ));
    }
    if from_store && record.resumes.is_none() {
        evidence.gap(unreadable(
            &format!("`{}`", scope.tables.resumes),
            "When resumed values arrived isn't shown.",
            scope.source,
        ));
    }
    if is_purged(run) {
        evidence.gap(EvidenceGap {
            kind: GapKind::Deleted,
            completeness: Completeness::Partial,
            detail: "The run was started with `purge_when_finished`, so the store deleted its input, context and output, and its entries' outputs and errors, when it finished.".into(),
            source: scope.source,
        });
    }
    if !from_store {
        evidence.gap(EvidenceGap {
            kind: GapKind::Unreadable,
            completeness: Completeness::Partial,
            detail: "Spinto read the run through `laravel::workflow::find`, which doesn't return its input, its context, its entries' outputs or its tokens.".into(),
            source: scope.source,
        });
    }

    RunFacts {
        execution: ExecutionFact {
            status: RunStatus::from_raw(&run.status),
            status_raw: run.status.clone(),
            activity: super::derive::activity(run, &record.steps, scope.read_at),
            source: scope.source,
        },
        evidence,
        observation: unobserved(),
        reconciliation: ReconciliationFact {
            outcome: CheckOutcome::NotRun,
            detail: "The records weren't compared with the runtime.".into(),
        },
        snapshot: snapshot(scope, (scope.read_at, scope.read_at), 0),
        behavior: BehaviorFact {
            outcome: CheckOutcome::NotRun,
            declared: 0,
            passed: 0,
            failed: 0,
            blocked: 0,
            not_run: 0,
            detail: NOT_EVALUATED.into(),
        },
    }
}

/// The observation fact of a run whose observations weren't read.
fn unobserved() -> ObservationFact {
    ObservationFact {
        availability: ObservationAvailability::Unavailable,
        completeness: Completeness::Unknown,
        freshness: ObservationFreshness::Unknown,
        written_through: Known::unknown("Spinto's observers don't record it yet"),
        known_lost: Known::unknown("Spinto's observers don't record it yet"),
        observers: Vec::new(),
        detail: "This read didn't include Spinto's observations.".into(),
    }
}

/// When the records were read, from the application's clock: a report's `read_at` is one time for all
/// it holds. They come from several queries, so they're never one moment.
pub(super) fn snapshot(
    scope: &Scope,
    (began, finished): (Timestamp, Timestamp),
    rereads: u32,
) -> SnapshotFact {
    let (consistency, detail) = if scope.source == Source::WorkflowStore {
        (
            SnapshotConsistency::Interval,
            "The run, its journal, its tokens, Spinto's observations and the runtime's own answer were read one after another between these times. A run that advanced in between can show parts of both moments.",
        )
    } else {
        (
            SnapshotConsistency::Unknown,
            "`laravel::workflow::find` doesn't say how it read the run. Spinto's observations were read after it.",
        )
    };

    SnapshotFact {
        consistency,
        read_started_at: began,
        read_finished_at: finished,
        rereads,
        detail: detail.into(),
    }
}

/// How the run's declared behaviors did together. `checks` are the results of the ones declared for
/// its workflow.
pub(crate) fn behavior(checks: &[EvidenceCheck]) -> BehaviorFact {
    let of = |outcome| {
        checks
            .iter()
            .filter(|check| check.outcome == outcome)
            .count() as u32
    };
    let (passed, failed, blocked, not_run) = (
        of(CheckOutcome::Pass),
        of(CheckOutcome::Fail),
        of(CheckOutcome::Blocked),
        of(CheckOutcome::NotRun),
    );
    let outcome = if failed > 0 {
        CheckOutcome::Fail
    } else if blocked > 0 {
        CheckOutcome::Blocked
    } else if not_run > 0 || checks.is_empty() {
        CheckOutcome::NotRun
    } else {
        CheckOutcome::Pass
    };
    let mut text = if checks.is_empty() {
        "No behavior is declared for this workflow.".to_owned()
    } else {
        format!(
            "{} declared for this workflow: {passed} passed, {failed} failed, {blocked} blocked, {not_run} not run.",
            checks.len()
        )
    };
    let withheld = checks
        .iter()
        .filter(|check| check.detail.starts_with(crate::checks::WITHHELD))
        .count();
    if withheld > 0 {
        text.push_str(&format!(
            " Records of the run are missing, so {withheld} of them would have passed or failed on the rest and count as blocked."
        ));
    }

    BehaviorFact {
        outcome,
        declared: checks.len() as u32,
        passed,
        failed,
        blocked,
        not_run,
        detail: text,
    }
}
