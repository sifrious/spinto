/*
 * The TypeScript mirror of src/contracts/evidence.rs. Change both together.
 */

import type { Activity, CheckOutcome, Known, RunStatus, Source, Timestamp } from './spinto';

/**
 * Whether something holds everything it was asked for. For Spinto's observations `complete` means no
 * known gap, because a process that never loaded Spinto can't be ruled out.
 */
export type Completeness = 'complete' | 'partial' | 'unknown';

/** One read with a limit, a sample or a budget, and what that left out. */
export interface ReadBound {
    id: string;
    label: string;
    completeness: Completeness;
    limit: number | null;
    returned: number;
    total: Known<number>;
    nextCursor: string | null;
    window: string | null;
    reason: string | null;
}

export type GapKind =
    | 'readLimit'
    | 'budget'
    | 'deleted'
    | 'hidden'
    | 'unreadable'
    | 'mixedSnapshot'
    | 'beforeCoverage'
    | 'observerLoss'
    | 'observerStopped'
    | 'unobserved';

/** One thing a run's evidence is missing, or may be missing. */
export interface EvidenceGap {
    kind: GapKind;
    completeness: Completeness;
    detail: string;
    source: Source;
}

/** The independent facts about one run. None of them is derived from another. */
export interface RunFacts {
    execution: ExecutionFact;
    evidence: EvidenceFact;
    observation: ObservationFact;
    reconciliation: ReconciliationFact;
    snapshot: SnapshotFact;
    behavior: BehaviorFact;
}

/** What the runtime says about the run. */
export interface ExecutionFact {
    status: RunStatus;
    statusRaw: string;
    activity: Activity;
    source: Source;
}

/** Whether Spinto holds everything it was asked to show about the run. */
export interface EvidenceFact {
    completeness: Completeness;
    gaps: EvidenceGap[];
    bounds: ReadBound[];
}

/** What Spinto's own observer covered of the run. Separate from whether its records merged. */
export interface ObservationFact {
    availability: 'available' | 'none' | 'unavailable';
    completeness: Completeness;
    freshness: 'current' | 'stale' | 'unknown';
    writtenThrough: Known<Timestamp>;
    knownLost: Known<number>;
    observers: ObserverCoverage[];
    detail: string;
}

/** One process's observer, over one lifetime of that process. */
export interface ObserverCoverage {
    observer: string;
    host: string;
    pid: number;
    startedAt: Timestamp;
    flushedThrough: Known<Timestamp>;
    stoppedAt: Known<Timestamp>;
    dropped: Known<number>;
}

/** Whether the records Spinto read agree with the runtime's own API. Agreement isn't completeness. */
export interface ReconciliationFact {
    outcome: CheckOutcome;
    detail: string;
}

/** Whether the run's records were read at one moment. */
export interface SnapshotFact {
    consistency: 'atomic' | 'interval' | 'unknown';
    readStartedAt: Timestamp;
    readFinishedAt: Timestamp;
    rereads: number;
    detail: string;
}

/** The run's declared behaviors together. `notRun` when none is declared. */
export interface BehaviorFact {
    outcome: CheckOutcome;
    declared: number;
    passed: number;
    failed: number;
    blocked: number;
    notRun: number;
    /** What was declared and evaluated, or why nothing was. */
    detail: string;
}
