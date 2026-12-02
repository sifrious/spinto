//! The independent facts about a run (R100), from the records the run detail was built from. The
//! reader fills in what only it knows: whether the runtime agrees, when it finished reading, what
//! the observer covered and how the declared behaviors did.

use laravel::time::Timestamp;

use super::derive::{self, is_purged};
use super::rows::{RunRecord, Scope};
use crate::contracts::evidence::{
    BehaviorFact, Completeness, EvidenceFact, EvidenceGap, ExecutionFact, GapKind,
    ObservationAvailability, ObservationFact, ObservationFreshness, ReadBound, ReconciliationFact,
    RunFacts, SnapshotConsistency, SnapshotFact,
};
use crate::contracts::{Activity, CheckOutcome, EvidenceCheck, Known, RunStatus, Source};

/// Why a read without its behaviors has no outcome for them.
const NOT_EVALUATED: &str = "This read doesn't evaluate declared behaviors.";

/// Why a record of Spinto 0.1 has no facts.
const UNRECORDED: &str = "Spinto 0.1 wrote this record, and didn't write facts.";

impl RunFacts {
    /// The facts of a run detail without any, as Spinto 0.1 wrote them.
    pub(crate) fn unrecorded() -> Self {
        Self {
            execution: ExecutionFact {
                status: RunStatus::Unrecognized,
                status_raw: "not recorded".into(),
                activity: Activity::Unknown,
                source: Source::Derived,
            },
            evidence: EvidenceFact {
                completeness: Completeness::Unknown,
                gaps: vec![EvidenceGap {
                    kind: GapKind::Unreadable,
                    completeness: Completeness::Unknown,
                    detail: UNRECORDED.into(),
                    source: Source::Derived,
                }],
                bounds: Vec::new(),
            },
            observation: unobserved(UNRECORDED),
            reconciliation: ReconciliationFact {
                outcome: CheckOutcome::NotRun,
                detail: UNRECORDED.into(),
            },
            snapshot: SnapshotFact {
                consistency: SnapshotConsistency::Unknown,
                read_started_at: Timestamp::UNIX_EPOCH,
                read_finished_at: Timestamp::UNIX_EPOCH,
                rereads: 0,
                detail: format!("{UNRECORDED} The times here aren't when it was read."),
            },
            behavior: BehaviorFact {
                detail: UNRECORDED.into(),
                ..behavior(&[], 0)
            },
        }
    }
}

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

    /// The first gap that hides whole records from a result: something missing that the records left
    /// can't show. Deleted values say so where they would be. The runtime's API leaves out the tokens,
    /// and returns every entry, so a result drawn `from_entries` alone has all it needs.
    pub(crate) fn missing_records(&self, from_entries: bool) -> Option<&EvidenceGap> {
        self.gaps.iter().find(|gap| match gap.kind {
            GapKind::ReadLimit => true,
            GapKind::Unreadable => !(from_entries && gap.source == Source::RuntimeApi),
            _ => false,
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
pub(super) fn of_record(record: &RunRecord, activity: Activity, scope: &Scope) -> RunFacts {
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
    if let Some(cut) = run.cut.as_ref().filter(|cut| cut.pending_unread)
        && cut.earlier.is_none()
        && !RunStatus::from_raw(&run.status).has_ended()
    {
        let tokens = derive::waiting_for(&record.steps).len() as u64;
        evidence.bound(
            ReadBound::cut(
                "waitingFor",
                "Tokens the run waits for",
                cut.read,
                tokens,
                Known::unknown("Spinto didn't read them all"),
                "An entry that wasn't read is pending, and the run may wait for its token too.",
            ),
            scope.source,
        );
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
            activity,
            source: scope.source,
        },
        evidence,
        observation: unobserved("This read didn't include Spinto's observations."),
        reconciliation: ReconciliationFact {
            outcome: CheckOutcome::NotRun,
            detail: "The records weren't compared with the runtime.".into(),
        },
        snapshot: snapshot(scope, &[], (scope.read_at, scope.read_at), 0),
        behavior: BehaviorFact {
            detail: NOT_EVALUATED.into(),
            ..behavior(&[], 0)
        },
    }
}

/// The observation fact of a run whose observations weren't read.
fn unobserved(why: &str) -> ObservationFact {
    ObservationFact {
        availability: ObservationAvailability::Unavailable,
        completeness: Completeness::Unknown,
        freshness: ObservationFreshness::Unknown,
        written_through: Known::unknown("Spinto's observers don't record it yet"),
        known_lost: Known::unknown("Spinto's observers don't record it yet"),
        observers: Vec::new(),
        detail: why.into(),
    }
}

/// When the records were read, from the application's clock: a report's `read_at` is one time for all
/// it holds. They come from several queries, so they're never one moment. `also` names what was read
/// besides the run and its journal.
pub(super) fn snapshot(
    scope: &Scope,
    also: &[&str],
    (began, finished): (Timestamp, Timestamp),
    rereads: u32,
) -> SnapshotFact {
    let (consistency, detail) = if scope.source == Source::WorkflowStore {
        let read = ["the run", "its journal"].iter().chain(also);
        let read: Vec<&str> = read.copied().collect();
        let (last, others) = read.split_last().expect("the run and its journal");
        (
            SnapshotConsistency::Interval,
            format!(
                "Spinto read {} and {last} one after another between these times. A run that advanced in between can show parts of both moments.",
                others.join(", ")
            ),
        )
    } else {
        let then = if also.is_empty() {
            ""
        } else {
            " Spinto's observations were read after it."
        };
        (
            SnapshotConsistency::Unknown,
            format!("`laravel::workflow::find` doesn't say how it read the run.{then}"),
        )
    };

    SnapshotFact {
        consistency,
        read_started_at: began,
        read_finished_at: finished,
        rereads,
        detail,
    }
}

/// How the run's declared behaviors did together. `checks` are the results of the ones declared for
/// its workflow, and `withheld` is how many of them missing records blocked.
pub(crate) fn behavior(checks: &[EvidenceCheck], withheld: usize) -> BehaviorFact {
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
    if withheld > 0 {
        text.push_str(&format!(
            " Records of the run are missing, so {withheld} of them can't be judged and count as blocked."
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
