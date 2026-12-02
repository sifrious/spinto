/*
 * Queue sizes, failed jobs and batches (SPEC R20–R22), in the shape of the queue contract. Until
 * resources/js/contracts/ carries these records, they are written here; then this file re-exports them from
 * ../../contracts/spinto, and nothing that imports them changes.
 */
import type { Action, ErrorRecord, EvidenceCheck, Known, Paginated, Payload, Provenance, Timestamp } from '../../contracts/spinto';
import type { CloudLink } from '../platform/types';

/** How a driver counts the jobs on a queue: every one, or an estimate, as SQS gives. */
export type SizeAccuracy = 'exact' | 'approximate';

/**
 * A configured connection's queue, with the driver's counts at read time. Every count shares the driver's answer: a
 * value, or the same absence when the driver keeps no jobs or doesn't count them. A count the driver didn't report is
 * never 0.
 */
export interface QueueDepth {
    connection: string;
    driver: string;
    queue: string;
    isDefault: boolean;
    accuracy: Known<SizeAccuracy>;
    pending: Known<number>;
    delayed: Known<number>;
    reserved: Known<number>;
    oldestPendingAt: Known<Timestamp>;
    oldestPendingAgeMs: Known<number>;
    provenance: Provenance;
}

/** One row of the `failed_jobs` table: a job that failed for good. */
export interface FailedJob {
    id: number;
    /** The job's ID, which `queue:retry` and `queue:forget` take. */
    jobId: string;
    name: Known<string>;
    connection: string;
    queue: string;
    failedAt: Timestamp;
    error: ErrorRecord;
    payload: Payload;
    contextKeys: Known<string[]>;
    batchId: Known<string>;
    actions: Action[];
    provenance: Provenance;
}

/** The failed jobs list: the rows Spinto can read, and where Laravel Cloud keeps the rest. */
export interface FailedJobs {
    page: Known<Paginated<FailedJob>>;
    cloud: Known<CloudLink>;
    /** Commands for every failed job at once. */
    actions: Action[];
}

export type BatchState = 'inProgress' | 'finished' | 'cancelled';

/** One row of `job_batches`. */
export interface BatchSummary {
    id: string;
    name: Known<string>;
    state: BatchState;
    totalJobs: number;
    pendingJobs: number;
    failedJobs: number;
    /** Jobs that succeeded or were skipped. */
    processedJobs: number;
    allowFailures: Known<boolean>;
    createdAt: Timestamp;
    cancelledAt: Known<Timestamp>;
    finishedAt: Known<Timestamp>;
    provenance: Provenance;
}

export type MemberStatus = 'pending' | 'succeeded' | 'failed' | 'skipped' | 'unrecognized';

export interface BatchMember {
    jobId: string;
    status: MemberStatus;
    statusRaw: string;
}

/** One batch with its members, up to a limit an evidence check names. */
export interface BatchDetail {
    batch: BatchSummary;
    members: BatchMember[];
    membersByStatus: Record<string, number>;
    actions: Action[];
    evidence: EvidenceCheck[];
}
