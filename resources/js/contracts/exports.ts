/*
 * spinto.v1 reports: the TypeScript mirror of src/contracts/exports.rs. Change both together. A report is the records
 * one page shows for the chosen filters, cut to the chosen sections, with the filters, the read time and the omitted
 * sections attached. The JSON download and the printable page are the same value.
 */
import type { RunFacts } from './evidence';
import type { AttemptTree } from './observations';
import type { BatchSummary, FailedJobs, QueueDepth } from './queues';
import type {
    Capabilities,
    Entry,
    ErrorRecord,
    EvidenceCheck,
    ExecutionGraph,
    Known,
    Paginated,
    Payload,
    Provenance,
    RunSummary,
    TimelineEvent,
    Timestamp,
    WaitCondition,
} from './spinto';

export type ReportKind = 'run' | 'runs' | 'failures' | 'waiting' | 'queues' | 'environment';

export interface ReportFilter {
    key: string;
    label: string;
    value: string;
    /** The value as the page's filter shows it, such as `Last 7 days` for `7d`. */
    text: string;
}

export interface ReportSection {
    key: string;
    label: string;
    /** Why an omitted section is left out; `null` for an included one. */
    reason: string | null;
}

/** How many of each status and workflow a list report holds. Counted from those runs only. */
export interface RunCounts {
    runs: number;
    byStatus: Record<string, number>;
    byWorkflow: Record<string, number>;
}

/** The records of the included sections. Each report kind fills its own fields. */
export interface ReportRecords {
    run?: RunSummary;
    error?: Known<ErrorRecord>;
    contextKeys?: Known<string[]>;
    graph?: ExecutionGraph;
    timeline?: TimelineEvent[];
    entries?: Entry[];
    waits?: WaitCondition[];
    evidence?: EvidenceCheck[];
    facts?: RunFacts;
    attemptTree?: AttemptTree;
    input?: Payload;
    output?: Payload;
    summary?: RunCounts;
    runs?: Paginated<RunSummary>;
    queues?: QueueDepth[];
    failedJobs?: FailedJobs;
    batches?: Paginated<BatchSummary>;
    capabilities?: Capabilities;
}

export interface Report {
    contractVersion: string;
    kind: ReportKind;
    title: string;
    application: string;
    readAt: Timestamp;
    filters: ReportFilter[];
    sections: ReportSection[];
    omitted: ReportSection[];
    payloads: 'redacted' | 'hidden';
    provenance: Provenance[];
    records: ReportRecords;
}
