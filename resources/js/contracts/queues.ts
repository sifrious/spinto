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
    provenance: Provenance;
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
