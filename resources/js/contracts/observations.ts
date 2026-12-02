/*
 * spinto.v1 observations: the TypeScript mirror of src/contracts/observations.rs. Change both
 * together. tests/fixtures/observations.*.json are serialized by the Rust types.
 */

import type { ReadBound } from './evidence';
import type { AttemptOutcome, DurationStats, ErrorRecord, Known, Provenance, Source, Timestamp } from './spinto';

/** A record without a trace ID carries `unsupported` instead, saying tracing isn't configured. */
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
    /** `succeeded`, `released`, `deleted`, `debounced`, `missing models`, `retrying` or `failed`. */
    outcome: Known<string>;
    finishedAt: Known<Timestamp>;
    durationMs: Known<number>;
    error: Known<ErrorRecord>;
    runs: string[];
    trace: Known<TraceLink>;
    /** `observation`, or `derived` for an attempt number Spinto has no observation of. */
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

export interface JobHistory {
    job: string;
    name: Known<string>;
    queue: Known<string>;
    attempts: JobAttempt[];
    failed: Known<ErrorRecord>;
    runs: RunJobLink[];
    provenance: Provenance;
    /** What a limit cut while reading the job. Absent when nothing was. */
    bounds?: ReadBound[];
}

export interface JobNameThroughput {
    name: string;
    attempts: number;
    byOutcome: Record<string, number>;
    durations: DurationStats;
}

export interface JobThroughput {
    range: string;
    since: Timestamp;
    until: Timestamp;
    attempts: number;
    perMinute: number;
    byOutcome: Record<string, number>;
    durations: DurationStats;
    jobs: JobNameThroughput[];
    aggregation: string[];
    /** What a limit cut while counting. Absent when nothing was. */
    bounds?: ReadBound[];
}

export type WorkerLiveness = 'seen' | 'notSeen';

export interface Worker {
    host: string;
    pid: number;
    startedAt: Timestamp;
    connection: string;
    queues: string[];
    lastSeenAt: Timestamp;
    liveness: WorkerLiveness;
    notSeenAfter: Timestamp;
    source: Source;
}

export interface Workers {
    checkInSeconds: number;
    workers: Worker[];
    provenance: Provenance;
    /** What a limit cut while reading the check-ins. Absent when nothing was. */
    bounds?: ReadBound[];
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
    gaps: string[];
    provenance: Provenance;
}
