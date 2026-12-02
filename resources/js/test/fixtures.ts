/*
 * Fixture props for the page tests. They prove how pages present records, never what the runtime records: the
 * values are made up, and every record says so in its provenance.
 */
import type { Column, Filter, Overview, Panel, RunFilters, RunSummary, StatWidget, Table, WorkflowDefinition } from '../contracts/spinto';
import type { OverviewData } from '../pages/Overview';

export const now = Date.parse('2026-12-01T12:00:00Z');

const ago = (seconds: number) => new Date(now - seconds * 1000).toISOString();
const ahead = (seconds: number) => new Date(now + seconds * 1000).toISOString();

export const panel: Panel = {
    id: 'spinto',
    brand: 'Spinto',
    path: '/spinto',
    // As src/dashboard/handlers/mod.rs lists the sections whose pages exist.
    navigation: [
        { key: 'overview', label: 'Overview', href: '/spinto', icon: 'squares-2x2', badge: null, group: null },
        { key: 'runs', label: 'Runs', href: '/spinto/runs', icon: 'queue-list', badge: null, group: 'Workflows' },
        { key: 'failures', label: 'Failures', href: '/spinto/failures', icon: 'exclamation-triangle', badge: null, group: 'Workflows' },
        { key: 'waiting', label: 'Waiting', href: '/spinto/waiting', icon: 'pause-circle', badge: null, group: 'Workflows' },
        { key: 'workflows', label: 'Definitions', href: '/spinto/workflows', icon: 'rectangle-stack', badge: null, group: 'Workflows' },
        { key: 'queues', label: 'Queues', href: '/spinto/queues', icon: 'inbox-stack', badge: null, group: 'Queues' },
        { key: 'failed-jobs', label: 'Failed jobs', href: '/spinto/failed-jobs', icon: 'exclamation-circle', badge: null, group: 'Queues' },
        { key: 'batches', label: 'Batches', href: '/spinto/batches', icon: 'rectangle-group', badge: null, group: 'Queues' },
        { key: 'workers', label: 'Workers', href: '/spinto/workers', icon: 'cpu-chip', badge: null, group: 'Queues' },
        { key: 'traces', label: 'Traces', href: '/spinto/traces', icon: 'bars-3-bottom-left', badge: null, group: null },
        { key: 'verification', label: 'Verification', href: '/spinto/verification', icon: 'check-badge', badge: null, group: null },
        { key: 'environment', label: 'Environment', href: '/spinto/environment', icon: 'server-stack', badge: null, group: null },
    ],
    contractVersion: 'spinto.v1',
    readOnly: true,
    payloads: 'redacted',
};

export function run(overrides: Partial<RunSummary> = {}): RunSummary {
    return {
        id: '019ad2f4-7c1e-7b3a-9f10-4c2d8e6a1b07',
        workflow: 'customers.onboard',
        status: 'completed',
        statusRaw: 'completed',
        activity: 'finished',
        queue: 'default',
        createdAt: ago(300),
        finishedAt: { state: 'value', value: ago(282) },
        wakeAt: { state: 'none' },
        lastActivityAt: ago(282),
        durationMs: 18_000,
        durationIsFinal: true,
        currentEntry: { state: 'none' },
        tries: { state: 'value', value: 1 },
        failure: { state: 'none' },
        attributes: { customer: '42' },
        waitingFor: [],
        purged: false,
        provenance: { source: 'fixture', store: 'database', connection: null, table: 'workflow_runs', key: null, readAt: ago(0) },
        ...overrides,
    };
}

export const failedRun = run({
    id: '019ad2f5-0a44-7e21-8c3b-55aa01f2c9d3',
    status: 'failed',
    statusRaw: 'failed',
    currentEntry: { state: 'value', value: { id: 'e3', index: 2, kind: 'step', name: 'send_welcome_email', status: 'failed' } },
    tries: { state: 'value', value: 3 },
    failure: { state: 'value', value: { firstLine: 'SMTP connection refused', message: 'SMTP connection refused\n  at mail::send' } },
});

export const sleepingRun = run({
    id: '019ad2f6-1111-7000-8000-000000000001',
    status: 'waiting',
    statusRaw: 'waiting',
    activity: 'sleeping',
    finishedAt: { state: 'notYet' },
    wakeAt: { state: 'value', value: ahead(240) },
    durationIsFinal: false,
    currentEntry: { state: 'value', value: { id: 'e2', index: 1, kind: 'sleep', name: 'cool_off', status: 'pending' } },
});

export const awaitingRun = run({
    id: '019ad2f6-2222-7000-8000-000000000002',
    status: 'waiting',
    statusRaw: 'waiting',
    activity: 'awaitingResume',
    finishedAt: { state: 'notYet' },
    durationIsFinal: false,
    waitingFor: ['manager_approval'],
});

export const retryRun = run({
    id: '019ad2f6-3333-7000-8000-000000000003',
    status: 'waiting',
    statusRaw: 'waiting',
    activity: 'retryScheduled',
    finishedAt: { state: 'notYet' },
    wakeAt: { state: 'value', value: ahead(30) },
    durationIsFinal: false,
    tries: { state: 'value', value: 2 },
    currentEntry: { state: 'value', value: { id: 'e4', index: 3, kind: 'step', name: 'charge_card', status: 'pending' } },
});

/** The filters the handler parsed from the query string: none. */
export const noFilters: RunFilters = { status: null, workflow: null, search: null, attribute: null, range: null, cursor: null, perPage: 25 };

const column = (key: string, label: string, kind: Column['kind'], hiddenBelow: Column['hiddenBelow'] = null): Column => ({ key, label, kind, hiddenBelow });

export function filters(values: Partial<Record<'status' | 'workflow' | 'search' | 'range', string>> = {}): Filter[] {
    return [
        { key: 'search', label: 'Search', kind: 'search', options: [], value: values.search ?? null },
        {
            key: 'status',
            label: 'Status',
            kind: 'select',
            options: ['pending', 'running', 'waiting', 'completed', 'failed', 'cancelled'].map((value) => ({ value, label: value[0]!.toUpperCase() + value.slice(1), count: null })),
            value: values.status ?? null,
        },
        { key: 'workflow', label: 'Workflow', kind: 'select', options: [{ value: 'customers.onboard', label: 'customers.onboard', count: null }], value: values.workflow ?? null },
        {
            key: 'range',
            label: 'Created',
            kind: 'select',
            options: [
                { value: '1h', label: 'Last hour', count: null },
                { value: '24h', label: 'Last 24 hours', count: null },
            ],
            value: values.range ?? null,
        },
    ];
}

export function runsTable(values: Parameters<typeof filters>[0] = {}): Table {
    return {
        resource: 'runs',
        columns: [
            column('id', 'Run', 'identifier'),
            column('workflow', 'Workflow', 'text'),
            column('status', 'Status', 'status'),
            column('currentEntry', 'Current entry', 'entry', 'md'),
            column('tries', 'Tries', 'count', 'stacked'),
            column('createdAt', 'Started', 'timestamp', 'stacked'),
            column('lastActivityAt', 'Last activity', 'timestamp', 'stacked'),
            column('durationMs', 'Duration', 'duration', 'sm'),
            column('failure', 'Failure', 'error', 'lg'),
        ],
        filters: filters(values),
        emptyState: { heading: 'No runs yet', body: 'Runs appear here once your application starts a workflow and the runtime records it.' },
        recordKey: 'id',
        recordUrl: '/spinto/runs/{key}',
    };
}

export const waitingTable: Table = {
    ...runsTable(),
    resource: 'waiting',
    filters: filters().filter((filter) => filter.key !== 'status'),
    columns: [column('id', 'Run', 'identifier'), column('workflow', 'Workflow', 'text'), column('status', 'Status', 'status'), column('waitingFor', 'Waiting for', 'text')],
    emptyState: { heading: 'Nothing is waiting', body: 'No run is sleeping, waiting for a resume, or waiting to try a failed step again.' },
};

export const workflowsTable: Table = {
    resource: 'workflows',
    columns: [
        column('name', 'Workflow', 'text'),
        column('runs', 'Runs', 'count'),
        column('byStatus', 'By status', 'text', 'sm'),
        column('observedEntries', 'Steps observed in runs', 'text', 'md'),
        column('lastSeen', 'Latest run', 'timestamp', 'sm'),
    ],
    filters: [],
    emptyState: { heading: 'No workflows yet', body: 'A workflow appears here once the store has a run of it.' },
    recordKey: 'name',
    recordUrl: '/spinto/runs?workflow={key}',
};

export const workflow: WorkflowDefinition = {
    name: 'customers.onboard',
    registered: { state: 'unsupported', reason: 'Spinto lists workflows from their runs.' },
    runs: 48,
    firstSeen: { state: 'value', value: ago(86_400 * 3) },
    lastSeen: { state: 'value', value: ago(60) },
    byStatus: { completed: 40, failed: 3, waiting: 5 },
    observedEntries: ['create_account', 'cool_off', 'send_welcome_email', 'charge_card', 'manager_approval', 'notify_team', 'archive'],
};

export const overview: Overview = {
    range: '24h',
    since: { state: 'value', value: ago(86_400) },
    createdByStatus: { completed: 40, failed: 3, waiting: 5 },
    activeByActivity: { running: 2, sleeping: 1, awaitingResume: 1, retryScheduled: 1 },
    retriedSteps: 4,
    durations: { count: 43, p50Ms: { state: 'value', value: 1_200 }, p95Ms: { state: 'value', value: 18_000 }, maxMs: { state: 'value', value: 123_000 } },
    recentFailures: [failedRun],
    recentRuns: [run(), failedRun, sleepingRun],
    workflows: [{ workflow: 'customers.onboard', byStatus: { completed: 40, failed: 3, waiting: 5 } }],
    aggregation: ['Failed, Completed and Cancelled count runs created in the range, by their status now.', 'Durations are from creation to finish, of runs that finished in the range.'],
};

const stat = (key: string, label: string, value: number, tone: StatWidget['tone'], href: string): StatWidget => ({ key, label, value, counts: `Counts ${label.toLowerCase()} runs.`, tone, href });

export const overviewData: OverviewData = {
    overview,
    stats: [
        stat('running', 'Running', 2, 'info', '/spinto/runs?status=running'),
        stat('awaitingResume', 'Awaiting resume', 1, 'info', '/spinto/waiting'),
        stat('sleeping', 'Sleeping', 1, 'info', '/spinto/waiting'),
        stat('retryScheduled', 'Retry scheduled', 1, 'warning', '/spinto/waiting'),
        stat('failed', 'Failed', 3, 'danger', '/spinto/failures?range=24h'),
        stat('completed', 'Completed', 40, 'success', '/spinto/runs?status=completed&range=24h'),
        stat('cancelled', 'Cancelled', 2, 'neutral', '/spinto/runs?status=cancelled&range=24h'),
    ],
};

export const readError = {
    state: 'error' as const,
    error: {
        kind: 'storeError' as const,
        title: 'Spinto couldn’t read runs from the workflow store',
        hint: 'Check that the database is reachable and that the workflow migrations have run.',
        missing: [],
    },
};
