import type { ComponentType } from 'react';
import type { ListPageProps } from '../../components/admin';
import type { ReadBound, RunSummary, WorkflowDefinition } from '../../contracts/spinto';
import FailuresIndex from '../../pages/Failures/Index';
import Overview, { type OverviewPageProps } from '../../pages/Overview';
import RunsIndex from '../../pages/Runs/Index';
import WaitingIndex from '../../pages/Waiting/Index';
import WorkflowsIndex, { type WorkflowsPageProps } from '../../pages/Workflows/Index';
import BatchesIndex from '../../pages/Batches/Index';
import BatchShow, { type BatchPageProps } from '../../pages/Batches/Show';
import Environment, { type EnvironmentPageProps } from '../../pages/Environment';
import FailedJobsIndex, { type FailedJobsPageProps } from '../../pages/FailedJobs/Index';
import FailedJobShow, { type FailedJobPageProps } from '../../pages/FailedJobs/Show';
import QueuesIndex, { type QueuesPageProps } from '../../pages/Queues/Index';
import RunsShow, { type RunsShowProps } from '../../pages/Runs/Show';
import recordedCapabilities from '../../../../tests/fixtures/capabilities.json';
import type { Capabilities } from '../../contracts/spinto';
import { batches, batchesTable, depths, driverSizes, driverStates, failedJobs, failedJobsTable, finished, inProgress, queuesTable } from '../../components/queues/testing';
import { checkedRun, cutRun } from '../../components/workflows/testing/fixtures';
import JobShow, { type JobPageProps } from '../../pages/Jobs/Show';
import TracesIndex, { type TracesPageProps } from '../../pages/Traces/Index';
import VerificationIndex, { type VerificationPageProps } from '../../pages/Verification/Index';
import WorkersIndex, { type WorkersPageProps } from '../../pages/Workers/Index';
import { attempt, attemptsTable, coarse, observed } from '../../components/traces/testing';
import { results } from '../../components/verification/testing';
import { actions as workerActions, table as workersTable, workers } from '../../components/workers/testing';
import { awaitingRun, failedRun, noFilters, now, overview, overviewData, retryRun, run, runsTable, sleepingRun, waitingTable, workflow, workflowsTable } from '../fixtures';

type Preview = { component: string; page: ComponentType<never>; url: string; props: object };

const ago = (seconds: number) => new Date(now - seconds * 1000).toISOString();

let serial = 0x1000;
const id = () => `019ad2f${(serial++ % 16).toString(16)}-${(serial * 7919).toString(16).padStart(4, '0').slice(-4)}-7${(serial * 31).toString(16).padStart(3, '0').slice(-3)}-9${(serial * 131).toString(16).padStart(3, '0').slice(-3)}-${(serial * 104_729).toString(16).padStart(12, '0').slice(-12)}`;

const step = (index: number, name: string, status: 'pending' | 'completed' | 'failed' = 'pending') => ({ state: 'value' as const, value: { id: `e${index}`, index, kind: 'step' as const, name, status } });

const runs: RunSummary[] = [
    run({ id: id(), workflow: 'orders.fulfil', status: 'running', statusRaw: 'running', activity: 'running', createdAt: ago(12), lastActivityAt: ago(2), durationMs: 12_000, durationIsFinal: false, finishedAt: { state: 'notYet' }, currentEntry: step(1, 'reserve_stock') }),
    { ...retryRun, id: id(), createdAt: ago(95), lastActivityAt: ago(20) },
    run({ id: id(), workflow: 'customers.onboard', createdAt: ago(140), lastActivityAt: ago(122), durationMs: 18_000 }),
    { ...failedRun, id: id(), createdAt: ago(300), lastActivityAt: ago(260), durationMs: 41_200, finishedAt: { state: 'value', value: ago(260) } },
    { ...sleepingRun, id: id(), workflow: 'billing.invoice_month', createdAt: ago(900), lastActivityAt: ago(880), durationMs: 900_000 },
    { ...awaitingRun, id: id(), workflow: 'expenses.approve', createdAt: ago(3_600), lastActivityAt: ago(3_590), durationMs: 3_600_000, currentEntry: { state: 'value', value: { id: 'e2', index: 1, kind: 'wait', name: 'manager_approval', status: 'pending' } } },
    run({ id: id(), workflow: 'reports.nightly_export', createdAt: ago(7_200), lastActivityAt: ago(6_950), durationMs: 250_000 }),
    run({ id: id(), workflow: 'orders.fulfil', createdAt: ago(9_000), lastActivityAt: ago(8_996), durationMs: 3_900 }),
    run({
        id: id(),
        workflow: 'billing.invoice_month',
        status: 'failed',
        statusRaw: 'failed',
        createdAt: ago(14_000),
        lastActivityAt: ago(13_100),
        durationMs: 900_000,
        currentEntry: step(4, 'charge_card', 'failed'),
        tries: { state: 'value', value: 5 },
        failure: { state: 'value', value: { firstLine: 'card_declined: insufficient funds', message: 'card_declined: insufficient funds\n  request id req_8Hq2' } },
    }),
    run({ id: id(), workflow: 'customers.onboard', status: 'cancelled', statusRaw: 'cancelled', createdAt: ago(20_000), lastActivityAt: ago(19_400), durationMs: 600_000 }),
    run({ id: id(), workflow: 'reports.nightly_export', createdAt: ago(86_000), lastActivityAt: ago(85_700), durationMs: 300_000, tries: { state: 'unsupported', reason: 'This store records tries per step, not per run.' } }),
    run({ id: id(), workflow: 'customers.onboard', createdAt: ago(90_000), lastActivityAt: ago(89_990), durationMs: 10_400 }),
];

// The failure column as the failures and overview handlers describe it: never hidden.
const failuresColumns = (keys: string[]) =>
    runsTable()
        .columns.filter((column) => keys.includes(column.key))
        .map((column) => (column.key === 'failure' ? { ...column, label: 'Error', hiddenBelow: null } : column));

const page = <Row,>(items: Row[], nextCursor: string | null = '019ad2e0-0000-7000-8000-000000000000') => ({
    state: 'ok' as const,
    value: { items, perPage: 25, nextCursor, total: { state: 'value' as const, value: 1_284 } },
});

const bound = (id: string, label: string, reason: string): ReadBound => ({ id, label, completeness: 'partial', limit: 500, returned: 500, total: { state: 'unknown', reason: 'Spinto didn\'t count them' }, nextCursor: null, window: null, reason });

const list = (table: ListPageProps['table'], rows: RunSummary[], cursor?: string | null): ListPageProps => ({ table, filters: noFilters, pollSeconds: 0, rows: page(rows, cursor) });

const workflows: WorkflowDefinition[] = [
    { ...workflow, name: 'billing.invoice_month', runs: 312, byStatus: { completed: 301, failed: 9, waiting: 2 }, observedEntries: ['load_usage', 'price_lines', 'render_pdf', 'charge_card', 'email_invoice'] },
    workflow,
    { ...workflow, name: 'expenses.approve', runs: 57, byStatus: { completed: 49, waiting: 6, cancelled: 2 }, observedEntries: ['submit', 'manager_approval', 'reimburse'] },
    { ...workflow, name: 'orders.fulfil', runs: 803, byStatus: { running: 3, completed: 795, failed: 5 }, observedEntries: ['reserve_stock', 'pick', 'pack', 'ship'] },
    { ...workflow, name: 'reports.nightly_export', runs: 30, byStatus: { completed: 30 }, observedEntries: ['query', 'export'], firstSeen: { state: 'unavailable', reason: 'Its first runs were pruned.' } },
];

const overviewProps: Omit<OverviewPageProps, 'spinto'> = {
    range: '24h',
    ranges: ['1h', '24h', '7d', '30d', 'All'].map((label) => ({ value: label === 'All' ? 'all' : label, label, count: null })),
    pollSeconds: 0,
    runsTable: { ...runsTable(), filters: [], columns: runsTable().columns.filter((column) => ['id', 'workflow', 'status', 'currentEntry', 'createdAt', 'durationMs'].includes(column.key)) },
    failuresTable: { ...runsTable(), resource: 'failures', filters: [], columns: failuresColumns(['id', 'workflow', 'failure', 'createdAt']) },
    overview: {
        state: 'ok',
        value: {
            ...overviewData,
            overview: {
                ...overview,
                createdByStatus: { completed: 1_204, failed: 14, waiting: 9, running: 3, cancelled: 2 },
                recentFailures: runs.filter((summary) => summary.status === 'failed'),
                recentRuns: runs.slice(0, 6),
                workflows: workflows.map((definition) => ({ workflow: definition.name, byStatus: definition.byStatus })),
                aggregation: [
                    'Running, Awaiting resume, Sleeping and Retry scheduled count unfinished runs right now, however old they are.',
                    'Failed and Completed count runs created in the last 24 hours, by their status now.',
                    'Durations run from a run’s creation to its finish, for runs that finished in the last 24 hours.',
                    'Steps tried more than once counts steps in the range whose try count is above one.',
                ],
            },
            stats: overviewData.stats.map((stat) => ({ ...stat, value: { running: 3, awaitingResume: 6, sleeping: 2, retryScheduled: 1, failed: 14, completed: 1_204 }[stat.key] ?? stat.value })),
        },
    },
};

export const previews: Record<string, Preview> = {
    Overview: { component: 'Overview', page: Overview as ComponentType<never>, url: '/spinto', props: overviewProps },
    'Runs/Index': { component: 'Runs/Index', page: RunsIndex as ComponentType<never>, url: '/spinto/runs', props: list(runsTable(), runs) },
    'Runs/Index:empty': {
        component: 'Runs/Index',
        page: RunsIndex as ComponentType<never>,
        url: '/spinto/runs?status=failed&workflow=customers.onboard&range=1h',
        props: { ...list(runsTable({ status: 'failed', workflow: 'customers.onboard', range: '1h' }), [], null), rows: { state: 'ok', value: { items: [], perPage: 25, nextCursor: null, total: { state: 'value', value: 0 } } } },
    },
    'Failures/Index': {
        component: 'Failures/Index',
        page: FailuresIndex as ComponentType<never>,
        url: '/spinto/failures',
        props: list(
            { ...runsTable(), resource: 'failures', filters: runsTable().filters.filter((filter) => filter.key !== 'status'), columns: failuresColumns(['id', 'workflow', 'failure', 'currentEntry', 'tries', 'createdAt']) },
            runs.filter((summary) => summary.status === 'failed'),
            null,
        ),
    },
    'Waiting/Index': {
        component: 'Waiting/Index',
        page: WaitingIndex as ComponentType<never>,
        url: '/spinto/waiting',
        props: list(waitingTable, runs.filter((summary) => summary.status === 'waiting'), null),
    },
    'Workflows/Index': {
        component: 'Workflows/Index',
        page: WorkflowsIndex as ComponentType<never>,
        url: '/spinto/workflows',
        props: { table: workflowsTable, pollSeconds: 0, rows: { state: 'ok', value: { items: workflows, bounds: [] } } } satisfies WorkflowsPageProps,
    },
    'Runs/Index:cut': {
        component: 'Runs/Index',
        page: RunsIndex as ComponentType<never>,
        url: '/spinto/runs?search=acme',
        props: {
            ...list(runsTable({ search: 'acme' }), runs),
            rows: {
                state: 'ok',
                value: {
                    ...page(runs).value,
                    total: { state: 'unknown', reason: 'the search matched more label values than Spinto reads' },
                    bounds: [
                        bound('searchedValues', 'Label values that contain the search', 'The search matched more than 500 different label values. Runs labelled with the others aren\'t listed or counted. Search for more of the value to narrow it.'),
                        bound('pageEntries', 'Journal entries of the runs on this page', '2 of the runs have a longer journal than was left to read, so their current entry, tries and tokens are unknown here. A run\'s own page reads its newest entries.'),
                    ],
                },
            },
        } satisfies ListPageProps,
    },
    Environment: {
        component: 'Environment',
        page: Environment as ComponentType<never>,
        url: '/spinto/environment',
        props: { capabilities: { state: 'ok', value: capabilities() } } satisfies EnvironmentPageProps,
    },
    'Environment:drivers': {
        component: 'Environment',
        page: Environment as ComponentType<never>,
        url: '/spinto/environment',
        props: { capabilities: { state: 'ok', value: withDriverStates() } } satisfies EnvironmentPageProps,
    },
    'Environment:cloud': {
        component: 'Environment',
        page: Environment as ComponentType<never>,
        url: '/spinto/environment',
        props: { capabilities: { state: 'ok', value: onCloud() } } satisfies EnvironmentPageProps,
    },
    'Queues/Index': {
        component: 'Queues/Index',
        page: QueuesIndex as ComponentType<never>,
        url: '/spinto/queues',
        props: { table: queuesTable, pollSeconds: 0, rows: depths() } satisfies QueuesPageProps,
    },
    'Queues/Index:drivers': {
        component: 'Queues/Index',
        page: QueuesIndex as ComponentType<never>,
        url: '/spinto/queues',
        props: { table: queuesTable, pollSeconds: 0, rows: driverStates() } satisfies QueuesPageProps,
    },
    'FailedJobs/Index': {
        component: 'FailedJobs/Index',
        page: FailedJobsIndex as ComponentType<never>,
        url: '/spinto/failed-jobs',
        props: { table: failedJobsTable(), pollSeconds: 0, jobs: { state: 'ok', value: failedJobs() } } satisfies FailedJobsPageProps,
    },
    'FailedJobs/Index:cloud': {
        component: 'FailedJobs/Index',
        page: FailedJobsIndex as ComponentType<never>,
        url: '/spinto/failed-jobs?connection=cloud',
        props: {
            table: failedJobsTable({ connection: 'cloud' }),
            pollSeconds: 0,
            jobs: {
                state: 'ok',
                value: {
                    ...failedJobs(),
                    filters: { connection: 'cloud', queue: null, cursor: null, perPage: null },
                    page: { state: 'unsupported', reason: 'Laravel Cloud keeps the failed jobs of the `cloud` connection; the runtime never writes them to `failed_jobs`' },
                    cloud: { state: 'value', value: { url: 'https://cloud.laravel.com', configured: false, label: 'Queues, then Failed jobs' } },
                },
            },
        } satisfies FailedJobsPageProps,
    },
    'FailedJobs/Show': {
        component: 'FailedJobs/Show',
        page: FailedJobShow as ComponentType<never>,
        url: '/spinto/failed-jobs/1',
        props: { id: '1', job: { state: 'ok', value: firstFailedJob() } } satisfies FailedJobPageProps,
    },
    'Batches/Index': {
        component: 'Batches/Index',
        page: BatchesIndex as ComponentType<never>,
        url: '/spinto/batches',
        props: { table: batchesTable, filters: { cursor: null, perPage: null }, pollSeconds: 0, rows: { state: 'ok', value: batches() } },
    },
    'Batches/Show': {
        component: 'Batches/Show',
        page: BatchShow as ComponentType<never>,
        url: `/spinto/batches/${finished().batch.id}`,
        props: { id: finished().batch.id, pollSeconds: 0, detail: { state: 'ok', value: finished() } } satisfies BatchPageProps,
    },
    'Batches/Show:in-progress': {
        component: 'Batches/Show',
        page: BatchShow as ComponentType<never>,
        url: `/spinto/batches/${inProgress().batch.id}`,
        props: { id: inProgress().batch.id, pollSeconds: 0, detail: { state: 'ok', value: inProgress() } } satisfies BatchPageProps,
    },
    'Runs/Show:checks': {
        component: 'Runs/Show',
        page: RunsShow as ComponentType<never>,
        url: `/spinto/runs/${checkedRun().run.id}`,
        props: { runId: checkedRun().run.id, detail: checkedRun(), selected: null, unknownEntry: null, missing: null, unreadable: null, pollMs: 0 } satisfies RunsShowProps,
    },
    'Runs/Show:cut': {
        component: 'Runs/Show',
        page: RunsShow as ComponentType<never>,
        url: `/spinto/runs/${cutRun().run.id}`,
        props: { runId: cutRun().run.id, detail: cutRun(), selected: 'run:unread', unknownEntry: null, missing: null, unreadable: null, pollMs: 0 } satisfies RunsShowProps,
    },
    'Runs/Show:attempts': {
        component: 'Runs/Show',
        page: RunsShow as ComponentType<never>,
        url: `/spinto/runs/${observed.run().run.id}`,
        props: {
            runId: observed.run().run.id,
            detail: observed.run(),
            attempts: { state: 'ok', value: observed.tree() },
            selected: null,
            unknownEntry: null,
            missing: null,
            unreadable: null,
            pollMs: 0,
        } satisfies RunsShowProps,
    },
    'Workers/Index': {
        component: 'Workers/Index',
        page: WorkersIndex as ComponentType<never>,
        url: '/spinto/workers',
        props: {
            table: workersTable,
            pollSeconds: 0,
            workers: { state: 'ok', value: workers() },
            actions: workerActions,
            cloud: { state: 'unsupported', reason: 'the application isn’t on Laravel Cloud' },
        } satisfies WorkersPageProps,
    },
    'Traces/Index': {
        component: 'Traces/Index',
        page: TracesIndex as ComponentType<never>,
        url: '/spinto/traces',
        props: {
            table: attemptsTable(),
            pollSeconds: 0,
            tracing: {
                exporter: { state: 'unsupported', reason: 'tracing isn’t configured: neither OTEL_EXPORTER_OTLP_TRACES_ENDPOINT nor OTEL_EXPORTER_OTLP_ENDPOINT is set' },
                viewer: { state: 'unsupported', reason: 'SPINTO_TRACE_URL isn’t set, so trace IDs show without a link to a trace viewer' },
            },
            rows: { state: 'ok', value: observed.attempts() },
        } satisfies TracesPageProps,
    },
    'Traces/Index:coarse': {
        component: 'Traces/Index',
        page: TracesIndex as ComponentType<never>,
        url: '/spinto/traces',
        props: {
            table: attemptsTable(),
            pollSeconds: 0,
            tracing: {
                exporter: { state: 'unsupported', reason: 'tracing isn’t configured' },
                viewer: { state: 'unsupported', reason: 'SPINTO_TRACE_URL isn’t set' },
            },
            rows: { state: 'ok', value: { ...observed.attempts(), nextCursor: null, bounds: [coarse] } },
        } satisfies TracesPageProps,
    },
    'Jobs/Show': {
        component: 'Jobs/Show',
        page: JobShow as ComponentType<never>,
        url: `/spinto/jobs/${encodeURIComponent(observed.job().job)}`,
        props: { job: observed.job().job, pollSeconds: 0, history: { state: 'ok', value: observed.job() } } satisfies JobPageProps,
    },
    'Jobs/Show:retried': {
        component: 'Jobs/Show',
        page: JobShow as ComponentType<never>,
        url: `/spinto/jobs/${encodeURIComponent(observed.job().job)}`,
        props: {
            job: observed.job().job,
            pollSeconds: 0,
            history: {
                state: 'ok',
                value: {
                    ...observed.job(),
                    attempts: [
                        attempt(1, { outcome: { state: 'value', value: 'failed' }, error: { state: 'unknown', reason: 'Spinto has no observation of the error this job failed for good with' } }),
                        attempt(1),
                    ],
                },
            },
        } satisfies JobPageProps,
    },
    'Verification/Index': {
        component: 'Verification/Index',
        page: VerificationIndex as ComponentType<never>,
        url: '/spinto/verification',
        props: { window: 25, workflows: { state: 'ok', value: results() } } satisfies VerificationPageProps,
    },
};

function capabilities(): Capabilities {
    return structuredClone(recordedCapabilities) as Capabilities;
}

/** The same deployment with a queue driver in each state, one of them never asked. */
function withDriverStates(): Capabilities {
    return { ...capabilities(), queues: { ...capabilities().queues, sizes: driverSizes() } };
}

/** The same deployment on Laravel Cloud, as `LARAVEL_CLOUD=1` and a `cloud` connection report it. */
function onCloud(): Capabilities {
    const value = capabilities();
    const link = { url: 'https://cloud.laravel.com', configured: false, label: 'The environment’s queues, logs and workers' };

    value.queues.platform = { kind: 'laravelCloud', signals: ['LARAVEL_CLOUD=1', 'a `cloud` queue connection, from LARAVEL_CLOUD_MANAGED_QUEUES_CONFIG'], cloud: { state: 'value', value: link } };
    value.queues.cloudFailedJobs = { state: 'value', value: { ...link, label: 'Queues, then Failed jobs' } };
    value.queues.sizes = [...value.queues.sizes, { connection: 'cloud', driver: 'cloud', accuracy: { state: 'value', value: 'approximate' } }];

    return value;
}

function firstFailedJob() {
    const page = failedJobs().page;

    if (page.state !== 'value') throw new Error('The failed jobs fixture has a page.');

    return page.value.items[0]!;
}
