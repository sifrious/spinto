/*
 * A run's job attempts, the advances inside them and the step tries inside those, as Spinto observed them, with
 * their trace links (SPEC R25, R30–R32), in the shape of the observation contract. Until resources/js/contracts/
 * carries these records, they are written here; then this file re-exports them from ../../contracts/spinto, and
 * nothing that imports them changes.
 */
import type { AttemptOutcome, ErrorRecord, Known, Provenance, Source, Timestamp } from '../../contracts/spinto';

/** A trace identifier and the configured trace viewer's page for it. */
export interface TraceLink {
    traceId: string;
    url: Known<string>;
}

export interface JobAttempt {
    /** `connection:job_id`. */
    job: string;
    attempt: number;
    name: Known<string>;
    queue: Known<string>;
    outcome: Known<string>;
    finishedAt: Known<Timestamp>;
    durationMs: Known<number>;
    error: Known<ErrorRecord>;
    runs: string[];
    /** Unsupported, saying tracing isn't configured, when the attempt carries no trace identifier. */
    trace: Known<TraceLink>;
    source: Source;
}

export interface RunJobLink {
    runId: string;
    workflow: string;
    job: string;
    jobAttempt: number;
    advancedAt: Known<Timestamp>;
    advanceOutcome: Known<string>;
    jobOutcome: Known<string>;
    source: Source;
}

export interface TreeStepTry {
    entryId: string;
    name: string;
    attempt: number;
    /** `notYet` while the try runs. */
    outcome: Known<AttemptOutcome>;
    startedAt: Known<Timestamp>;
    finishedAt: Known<Timestamp>;
    durationMs: Known<number>;
    error: Known<ErrorRecord>;
}

export interface TreeAdvance {
    workflow: string;
    outcome: Known<string>;
    startedAt: Known<Timestamp>;
    finishedAt: Known<Timestamp>;
    durationMs: Known<number>;
    tries: TreeStepTry[];
}

export interface TreeJobAttempt {
    attempt: Known<JobAttempt>;
    advances: TreeAdvance[];
}

export interface AttemptTree {
    runId: string;
    jobAttempts: TreeJobAttempt[];
    links: RunJobLink[];
    /** Spans of time no observation covers, in words. */
    gaps: string[];
    provenance: Provenance;
}
