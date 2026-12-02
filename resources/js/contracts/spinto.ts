/*
 * spinto.v1: the TypeScript mirror of src/contracts/mod.rs and src/contracts/admin.rs.
 * Change both together. tests/fixtures/*.json are serialized by the Rust types and checked
 * against these types by `npm run types:check`.
 */

import type { ReadBound, RunFacts } from './evidence';
import type { QueueCapabilities } from './queues';

export * from './evidence';
export * from './queues';

export const CONTRACT_VERSION = 'spinto.v1';

/** ISO 8601 timestamp, as the server serializes `laravel::time::Timestamp`. */
export type Timestamp = string;

/** Absence has five distinct meanings that never collapse into one another. */
export type Known<T> =
    | { state: 'value'; value: T }
    | { state: 'none' }
    | { state: 'notYet' }
    | { state: 'unavailable'; reason: string }
    | { state: 'redacted'; reason: string }
    | { state: 'unsupported'; reason: string }
    | { state: 'unknown'; reason: string };

export type Source = 'workflowStore' | 'runtimeApi' | 'derived' | 'fixture' | 'observation' | 'queueStore';

export interface Provenance {
    source: Source;
    store: string;
    connection: string | null;
    table: string | null;
    key: string | null;
    readAt: Timestamp;
}

export type RunStatus = 'pending' | 'running' | 'waiting' | 'completed' | 'failed' | 'cancelled' | 'unrecognized';
export type Activity =
    | 'queued'
    | 'running'
    | 'sleeping'
    | 'awaitingResume'
    | 'retryScheduled'
    | 'overdue'
    | 'awaitingWorker'
    | 'leaseLapsed'
    | 'finished'
    | 'unknown';
export type EntryKind = 'step' | 'sleep' | 'wait' | 'inbox' | 'unrecognized';
export type EntryStatus = 'pending' | 'completed' | 'failed' | 'abandoned' | 'unrecognized';

export interface RedactedJson {
    json: unknown;
    redactedPaths: string[];
    truncated: boolean;
    bytes: number;
}

export type Payload = Known<RedactedJson>;

export interface ErrorRecord {
    message: string;
    firstLine: string;
}

export interface EntryRef {
    id: string;
    index: number;
    kind: EntryKind;
    name: string;
    status: EntryStatus;
}

export interface RunSummary {
    id: string;
    workflow: string;
    status: RunStatus;
    statusRaw: string;
    activity: Activity;
    queue: string;
    createdAt: Timestamp;
    finishedAt: Known<Timestamp>;
    wakeAt: Known<Timestamp>;
    lastActivityAt: Timestamp;
    durationMs: number;
    durationIsFinal: boolean;
    currentEntry: Known<EntryRef>;
    tries: Known<number>;
    failure: Known<ErrorRecord>;
    attributes: Record<string, string>;
    waitingFor: string[];
    purged: boolean;
    provenance: Provenance;
}

export type AttemptOutcome = 'succeeded' | 'failed' | 'failedWillRetry' | 'failedFinal' | 'interrupted';

export interface Attempt {
    number: number;
    outcome: AttemptOutcome;
    error: Known<ErrorRecord>;
    /** When Spinto's observer saw the try start; absent when it didn't. */
    startedAt?: Timestamp;
    finishedAt: Known<Timestamp>;
    retryAt: Known<Timestamp>;
    source: Source;
}

export interface Entry {
    id: string;
    index: number;
    kind: EntryKind;
    kindRaw: string;
    name: string;
    status: EntryStatus;
    statusRaw: string;
    tries: number;
    startedAt: Timestamp;
    finishedAt: Known<Timestamp>;
    wakeAt: Known<Timestamp>;
    /** An abandoned entry's stored wake or timeout time, which stopped applying when its run ended. Never shown as upcoming. */
    lapsedWakeAt?: Timestamp;
    /** How a wait or an inbox read ended: `notYet` while it is pending, `none` for an abandoned one and for any other entry. */
    endedBy: Known<WaitEnd>;
    /** Whether `endedBy` is the timeout, as Spinto 0.1 wrote it. Absent when that isn't known. */
    timedOut?: boolean;
    output: Payload;
    error: Known<ErrorRecord>;
    durationMs: Known<number>;
    attempts: Attempt[];
    provenance: Provenance;
}

export type WaitEnd = 'resumed' | 'timedOut';

export type WaitState = 'waiting' | 'resumed' | 'timedOut' | 'claimed' | 'abandoned' | 'unknown';

export interface WaitCondition {
    token: string;
    kind: EntryKind;
    entryId: Known<string>;
    state: WaitState;
    since: Known<Timestamp>;
    timeoutAt: Known<Timestamp>;
    resumedAt: Known<Timestamp>;
    provenance: Provenance;
}

export type TimelineKind =
    | 'runCreated'
    | 'entryReached'
    | 'entryCompleted'
    | 'entryFailed'
    | 'retryScheduled'
    | 'sleepScheduled'
    | 'waitResumed'
    | 'waitTimedOut'
    | 'runCompleted'
    | 'runFailed'
    | 'runCancelled'
    | 'scheduled'
    | 'tryStarted'
    | 'trySucceeded'
    | 'tryFailed'
    | 'tryInterrupted'
    | 'advanced'
    | 'gap';

export interface TimelineEvent {
    seq: number;
    at: Timestamp;
    kind: TimelineKind;
    entryId: string | null;
    label: string;
    detail: string | null;
    source: Source;
    field: string;
    /** What the event said before `earlier.until`, for a replay of the run as it stood then. The live view shows only the event. */
    earlier?: EarlierEvent;
}

/**
 * A timeline event as the records read before a later record changed it: an interrupted try was a started try until an
 * observation showed its job attempt had ended, and an abandoned entry was pending until its run ended.
 */
export interface EarlierEvent {
    until: Timestamp;
    kind: TimelineKind;
    label: string;
    detail: string | null;
}

export type GraphNodeKind = 'start' | 'step' | 'sleep' | 'wait' | 'inbox' | 'end' | 'frontier';

export interface GraphNode {
    /** An entry ID, or `run:start`, `run:end`, `run:frontier` or, for a journal longer than Spinto reads, `run:unread`. */
    id: string;
    entryIndex: number | null;
    kind: GraphNodeKind;
    label: string;
    status: EntryStatus | null;
    column: number;
    lane: number;
}

export interface GraphEdge {
    from: string;
    to: string;
    kind: 'observedSequence';
}

export type FrontierKind = 'finished' | 'suspended' | 'running' | 'queued';

export interface ExecutionGraph {
    nodes: GraphNode[];
    edges: GraphEdge[];
    frontier: { kind: FrontierKind; label: string };
}

export type CheckOutcome = 'pass' | 'fail' | 'blocked' | 'notRun';

export interface EvidenceCheck {
    id: string;
    label: string;
    outcome: CheckOutcome;
    detail: string;
    source: Source;
}
export * from './checks';

export interface RunDetail {
    run: RunSummary;
    input: Payload;
    output: Payload;
    error: Known<ErrorRecord>;
    contextKeys: Known<string[]>;
    entries: Entry[];
    waits: WaitCondition[];
    timeline: TimelineEvent[];
    graph: ExecutionGraph;
    evidence: EvidenceCheck[];
    /** How far the records above can be trusted. */
    facts: RunFacts;
}

export interface Paginated<T> {
    items: T[];
    perPage: number;
    nextCursor: string | null;
    total: Known<number>;
    /** What a limit cut while reading this page. Absent when nothing was. */
    bounds?: ReadBound[];
}

export interface RunFilters {
    status: string | null;
    workflow: string | null;
    search: string | null;
    attribute: string | null;
    range: string | null;
    cursor: string | null;
    perPage: number | null;
}

export interface DurationStats {
    count: number;
    p50Ms: Known<number>;
    p95Ms: Known<number>;
    maxMs: Known<number>;
}

export interface WorkflowTotals {
    workflow: string;
    byStatus: Record<string, number>;
}

export interface Overview {
    range: string;
    since: Known<Timestamp>;
    createdByStatus: Record<string, number>;
    activeByActivity: Record<string, number>;
    retriedSteps: number;
    durations: DurationStats;
    recentFailures: RunSummary[];
    recentRuns: RunSummary[];
    workflows: WorkflowTotals[];
    aggregation: string[];
    /** What a limit cut while counting. Absent when nothing was. */
    bounds?: ReadBound[];
}

export interface RegisteredWorkflow {
    rustType: string;
    queue: string | null;
}

export interface WorkflowDefinition {
    name: string;
    registered: Known<RegisteredWorkflow>;
    runs: number;
    firstSeen: Known<Timestamp>;
    lastSeen: Known<Timestamp>;
    byStatus: Record<string, number>;
    observedEntries: string[];
}

export interface StoreInfo {
    name: string;
    driver: string;
    connection: string | null;
    tables: Record<string, string>;
}

export interface SchemaCheck {
    outcome: CheckOutcome;
    missing: string[];
    detail: string;
}

export interface Capabilities {
    contractVersion: string;
    store: StoreInfo;
    listing: Known<boolean>;
    stepOutputs: Known<boolean>;
    attemptHistory: string;
    runtimeEvents: string[];
    readOnly: boolean;
    schema: SchemaCheck;
    payloads: string;
    queues: QueueCapabilities;
}

export * from './observations';
export * from './exports';

/* ----- admin layer (src/contracts/admin.rs) ----- */

export type Tone = 'neutral' | 'info' | 'success' | 'warning' | 'danger';

export interface NavigationItem {
    key: string;
    label: string;
    href: string;
    icon: string;
    badge: { count: number; tone: Tone } | null;
    /** The section the item is listed under, such as `Workflows`; `null` lists it on its own. */
    group: string | null;
}

export interface Panel {
    id: string;
    brand: string;
    path: string;
    navigation: NavigationItem[];
    contractVersion: string;
    readOnly: boolean;
    /** The payload policy, so an export offers payloads only when they may be shown. */
    payloads: 'redacted' | 'hidden';
}

export type ColumnKind = 'text' | 'identifier' | 'status' | 'timestamp' | 'duration' | 'entry' | 'count' | 'error';

export interface Column {
    key: string;
    label: string;
    kind: ColumnKind;
    hiddenBelow: 'sm' | 'md' | 'lg' | 'stacked' | null;
}

export interface FilterOption {
    value: string;
    label: string;
    count: number | null;
}

export interface Filter {
    key: string;
    label: string;
    kind: 'select' | 'search';
    options: FilterOption[];
    value: string | null;
}

export interface Table {
    resource: string;
    columns: Column[];
    filters: Filter[];
    emptyState: { heading: string; body: string };
    recordKey: string;
    recordUrl: string;
}

export interface StatWidget {
    key: string;
    label: string;
    value: number | null;
    counts: string;
    tone: Tone;
    href: string | null;
}

export interface Action {
    key: string;
    label: string;
    enabled: boolean;
    disabledReason: string | null;
    cliEquivalent: string | null;
}

/** Props every page receives from SpintoInertia::share. */
export interface SharedProps {
    spinto: Panel;
    errors: Record<string, string>;
    [key: string]: unknown;
}
