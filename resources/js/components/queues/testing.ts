import batchesPage from '../../../../tests/fixtures/queues.batches.json';
import finishedBatch from '../../../../tests/fixtures/queues.batch.finished.json';
import inProgressBatch from '../../../../tests/fixtures/queues.batch.in-progress.json';
import depthRows from '../../../../tests/fixtures/queues.depths.json';
import failedJobsPage from '../../../../tests/fixtures/queues.failed-jobs.json';
import type { BatchDetail, BatchSummary, Column, FailedJobs, Paginated, QueueDepth, QueueProbe, SizeSupport, Table } from '../../contracts/spinto';

/**
 * The queue reader's output for a real `demo:batch` run of the onboarding example: four jobs in one batch, one of
 * them failed. Each call returns a fresh copy, so a test may change it freely. Fixtures prove presentation only.
 */
const copy = <T>(fixture: unknown) => structuredClone(fixture) as T;

export const depths = () => copy<QueueDepth[]>(depthRows);
export const failedJobs = () => copy<FailedJobs>(failedJobsPage);
export const batches = () => copy<Paginated<BatchSummary>>(batchesPage);
export const finished = () => copy<BatchDetail>(finishedBatch);
export const inProgress = () => copy<BatchDetail>(inProgressBatch);

/** One queue per state a driver can be in, made from the recorded one. No driver was asked: presentation only. */
export function driverStates(): QueueDepth[] {
    const [recorded] = depths();
    const at = (time: string) => `2026-12-01T${time}Z`;
    const reads = (connection: string, driver: string, probe: QueueProbe, change: Partial<QueueDepth>): QueueDepth => ({ ...recorded!, connection, driver, probe, ...change });
    const without = (missing: { state: 'unknown' | 'unsupported'; reason: string }) => ({
        pending: missing,
        delayed: missing,
        reserved: missing,
        oldestPendingAgeMs: missing,
        accuracy: missing,
    });
    const timedOut = (driver: string) => `the \`${driver}\` driver didn't answer within 2 seconds`;
    const noRedis = "the `redis` driver isn't compiled into the application: `laravel-rust` needs its `redis` feature";

    return [
        reads('database', 'database', { state: 'fresh', askedAt: at('12:00:00'), answeredAt: at('12:00:00'), lastSuccessAt: at('12:00:00'), reason: null, detail: null }, {}),
        reads(
            'sqs',
            'sqs',
            { state: 'stale', askedAt: at('11:59:40'), answeredAt: null, lastSuccessAt: at('11:52:10'), reason: 'timedOut', detail: timedOut('sqs') },
            {
                queue: 'orders',
                pending: { state: 'value', value: 1_284 },
                delayed: { state: 'value', value: 12 },
                reserved: { state: 'value', value: 40 },
                oldestPendingAgeMs: { state: 'unsupported', reason: "the `sqs` driver doesn't report its oldest job" },
                accuracy: { state: 'value', value: 'approximate' },
            },
        ),
        reads('cloud', 'cloud', { state: 'unavailable', askedAt: at('11:59:58'), answeredAt: null, lastSuccessAt: null, reason: 'timedOut', detail: timedOut('cloud') }, without({ state: 'unknown', reason: timedOut('cloud') })),
        reads('redis', 'redis', { state: 'unsupported', askedAt: at('11:59:58'), answeredAt: at('11:59:58'), lastSuccessAt: null, reason: 'notCompiled', detail: noRedis }, without({ state: 'unsupported', reason: noRedis })),
    ];
}

/** The same drivers as the environment lists them, the first one never asked. */
export function driverSizes(): SizeSupport[] {
    const notAsked: QueueProbe = { state: 'notAsked', askedAt: null, answeredAt: null, lastSuccessAt: null, reason: null, detail: null };

    return driverStates().map(({ connection, driver, accuracy, probe }, index) => ({ connection, driver, accuracy, probe: index === 0 ? notAsked : probe! }));
}

const column = (key: string, label: string, kind: Column['kind'], hiddenBelow: Column['hiddenBelow'] = null): Column => ({ key, label, kind, hiddenBelow });

/** The tables `src/dashboard/handlers/queues.rs` describes. */
export const queuesTable: Table = {
    resource: 'queues',
    columns: [
        column('queue', 'Queue', 'text'),
        column('pending', 'Pending', 'count'),
        column('delayed', 'Delayed', 'count', 'sm'),
        column('reserved', 'Reserved', 'count', 'sm'),
        column('oldestPendingAgeMs', 'Oldest pending', 'duration', 'md'),
        column('accuracy', 'Counts', 'text', 'sm'),
    ],
    filters: [],
    emptyState: { heading: 'No queue connections', body: '`config.queue.connections` defines no connection to count.' },
    recordKey: 'connection',
    recordUrl: '',
};

export function failedJobsTable(values: { connection?: string; queue?: string } = {}): Table {
    return {
        resource: 'failed-jobs',
        columns: [
            column('name', 'Job', 'text'),
            column('error', 'Error', 'error'),
            column('queue', 'Queue', 'text', 'md'),
            column('failedAt', 'Failed', 'timestamp', 'sm'),
            column('jobId', 'Job ID', 'identifier', 'lg'),
        ],
        filters: [
            {
                key: 'connection',
                label: 'Connection',
                kind: 'select',
                options: ['cloud', 'database', 'sync'].map((name) => ({ value: name, label: name, count: null })),
                value: values.connection ?? null,
            },
            { key: 'queue', label: 'Queue', kind: 'search', options: [], value: values.queue ?? null },
        ],
        emptyState: { heading: 'No failed jobs', body: 'No job in the failed jobs table: none has failed for good, or they were retried or forgotten.' },
        recordKey: 'id',
        recordUrl: '/spinto/failed-jobs/{key}',
    };
}

export const batchesTable: Table = {
    resource: 'batches',
    columns: [
        column('name', 'Batch', 'text'),
        column('state', 'State', 'status'),
        column('progress', 'Jobs', 'text', 'sm'),
        column('createdAt', 'Created', 'timestamp', 'md'),
        column('finishedAt', 'Finished', 'timestamp', 'lg'),
    ],
    filters: [],
    emptyState: { heading: 'No batches', body: 'A batch appears here once your application dispatches one.' },
    recordKey: 'id',
    recordUrl: '/spinto/batches/{key}',
};
