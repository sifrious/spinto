/*
 * spinto.v1 queue records: the TypeScript mirror of src/contracts/queues.rs. Change both together.
 * tests/fixtures/queues.*.json are serialized by the Rust types from real rows.
 */
import type { Action, ErrorRecord, EvidenceCheck, Known, Paginated, Payload, Provenance, SchemaCheck, Timestamp } from './spinto';

export type SizeAccuracy = 'exact' | 'approximate';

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
    /** Records from 0.1.0 have none. */
    probe?: QueueProbe;
    provenance: Provenance;
}

/**
 * `fresh`: the driver gave these counts for this read, or at most a second before it. `stale`: it gave them earlier, and
 * hasn't since. `unavailable`: it can't be asked or doesn't answer, and there are no earlier counts. `unsupported`: it
 * keeps or counts no jobs, or isn't compiled in. `notAsked`: Spinto hasn't asked for this queue, or didn't have the time
 * to wait for an answer, and has no earlier counts.
 */
export type ProbeState = 'fresh' | 'stale' | 'unavailable' | 'unsupported' | 'notAsked';

export type ProbeReason = 'timedOut' | 'failed' | 'outOfTime' | 'paused' | 'noRoom' | 'notCompiled' | 'keepsNoJobs' | 'doesNotCount';

export interface QueueProbe {
    state: ProbeState;
    askedAt: Timestamp | null;
    answeredAt: Timestamp | null;
    lastSuccessAt: Timestamp | null;
    reason: ProbeReason | null;
    /** The reason in words, from a fixed set. */
    detail: string | null;
}

export interface CloudLink {
    url: string;
    configured: boolean;
    label: string;
}

export interface FailedJob {
    id: number;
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

export interface FailedJobFilters {
    connection: string | null;
    queue: string | null;
    cursor: string | null;
    perPage: number | null;
}

export interface FailedJobs {
    filters: FailedJobFilters;
    page: Known<Paginated<FailedJob>>;
    cloud: Known<CloudLink>;
    actions: Action[];
}

export type BatchState = 'inProgress' | 'finished' | 'cancelled';

export interface BatchSummary {
    id: string;
    name: Known<string>;
    state: BatchState;
    totalJobs: number;
    pendingJobs: number;
    failedJobs: number;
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

export interface BatchDetail {
    batch: BatchSummary;
    members: BatchMember[];
    membersByStatus: Record<string, number>;
    actions: Action[];
    evidence: EvidenceCheck[];
}

export interface BatchFilters {
    cursor: string | null;
    perPage: number | null;
}

export interface SizeSupport {
    connection: string;
    driver: string;
    accuracy: Known<SizeAccuracy>;
    /** Records from 0.1.0 have none. */
    probe?: QueueProbe;
}

export interface TableSource {
    connection: string | null;
    tables: string[];
    schema: SchemaCheck;
}

export type PlatformKind = 'laravelCloud' | 'selfHosted';

export interface Platform {
    kind: PlatformKind;
    signals: string[];
    cloud: Known<CloudLink>;
}

export interface QueueCapabilities {
    sizes: SizeSupport[];
    failedJobs: Known<TableSource>;
    cloudFailedJobs: Known<CloudLink>;
    batches: Known<TableSource>;
    jobHistory: Known<TableSource>;
    tracing: Known<string>;
    platform: Platform;
}
