import type { AttemptTree, JobAttempt, JobHistory, TraceLink, TreeAdvance } from './types';
import recordedAttempts from '../../../../tests/fixtures/observations.job-attempts.json';
import recordedJob from '../../../../tests/fixtures/observations.job.json';
import recordedRun from '../../../../tests/fixtures/observations.run.json';
import recordedTree from '../../../../tests/fixtures/observations.attempt-tree.json';
import type { Known, Paginated, ReadBound, RunDetail, Table } from '../../contracts/spinto';

/*
 * Hand-built in the shape of the observation contract, provenance `fixture`. These prove how the attempt tree is drawn,
 * never what the observer records.
 */
export const run = '019ad2f4-7c1e-7b3a-9f10-4c2d8e6a1b07';
export const readAt = '2026-12-02T10:00:30Z';
export const untraced: Known<TraceLink> = { state: 'unsupported', reason: "tracing isn't configured" };

export function attempt(number: number, overrides: Partial<JobAttempt> = {}): JobAttempt {
    return {
        job: 'database:42',
        attempt: number,
        name: { state: 'value', value: 'laravel.workflow.advance.v1' },
        queue: { state: 'value', value: 'default' },
        outcome: { state: 'value', value: 'succeeded' },
        finishedAt: { state: 'value', value: '2026-12-02T10:00:10Z' },
        durationMs: { state: 'value', value: 10_000 },
        error: { state: 'none' },
        runs: [run],
        trace: untraced,
        source: 'observation',
        ...overrides,
    };
}

export function advance(overrides: Partial<TreeAdvance> = {}): TreeAdvance {
    return {
        workflow: 'customers.onboard',
        outcome: { state: 'value', value: 'completed' },
        startedAt: { state: 'value', value: '2026-12-02T10:00:00.5Z' },
        finishedAt: { state: 'value', value: '2026-12-02T10:00:09.5Z' },
        durationMs: { state: 'value', value: 9_000 },
        tries: [
            {
                entryId: 'step:charge card',
                name: 'charge card',
                attempt: 1,
                outcome: { state: 'value', value: 'succeeded' },
                startedAt: { state: 'value', value: '2026-12-02T10:00:01Z' },
                finishedAt: { state: 'value', value: '2026-12-02T10:00:04Z' },
                durationMs: { state: 'value', value: 3_000 },
                error: { state: 'none' },
            },
        ],
        ...overrides,
    };
}

export function tree(overrides: Partial<AttemptTree> = {}): AttemptTree {
    return {
        runId: run,
        jobAttempts: [{ attempt: { state: 'value', value: attempt(1) }, advances: [advance()] }],
        links: [],
        gaps: [],
        provenance: { source: 'fixture', store: 'spinto', connection: null, table: 'spinto_observations', key: null, readAt },
        ...overrides,
    };
}

/*
 * What the observer recorded for a real run of the example, from tests/fixtures/observations.*.json: its attempt tree,
 * the run as Spinto read it with its observed tries, the newest job attempts, and one job that advanced it twice.
 */

export const observed = {
    tree: () => structuredClone(recordedTree) as AttemptTree,
    run: () => structuredClone(recordedRun) as RunDetail,
    attempts: () => structuredClone(recordedAttempts) as Paginated<JobAttempt>,
    job: () => structuredClone(recordedJob) as JobHistory,
};

/** The job attempts table `observed.rs` sends, with every filter unset. */
/** The bound Spinto adds when the connection's `time_precision` is lower than the attempts' times were stored with. */
export const coarse: ReadBound = {
    id: 'jobAttempts',
    label: 'Job attempts',
    completeness: 'partial',
    limit: 25,
    returned: 25,
    total: { state: 'unknown', reason: 'Spinto doesn’t count them' },
    nextCursor: null,
    window: 'the newest attempts',
    reason: 'There are older ones, but the database connection\'s `time_precision` is lower than these attempts\' times were stored with, so Spinto can\'t go on from one of them without losing attempts; set it back to 6 (`DB_TIME_PRECISION` for the default connection) to page through them.',
};

export function attemptsTable(): Table {
    return {
        resource: 'job-attempts',
        columns: [
            { key: 'name', label: 'Job', kind: 'text', hiddenBelow: null },
            { key: 'outcome', label: 'Outcome', kind: 'status', hiddenBelow: null },
            { key: 'trace', label: 'Trace', kind: 'text', hiddenBelow: 'sm' },
            { key: 'finishedAt', label: 'Finished', kind: 'timestamp', hiddenBelow: 'sm' },
            { key: 'durationMs', label: 'Duration', kind: 'duration', hiddenBelow: 'md' },
            { key: 'queue', label: 'Queue', kind: 'text', hiddenBelow: 'lg' },
        ],
        filters: [
            {
                key: 'name',
                label: 'Job',
                kind: 'select',
                options: [{ value: 'laravel.workflow.advance.v1', label: 'laravel.workflow.advance.v1', count: 5 }],
                value: null,
            },
            {
                key: 'outcome',
                label: 'Outcome',
                kind: 'select',
                options: ['succeeded', 'failed', 'retrying', 'released', 'deleted', 'debounced', 'missing models'].map((value) => ({
                    value,
                    label: value.charAt(0).toUpperCase() + value.slice(1),
                    count: value === 'succeeded' ? 5 : 0,
                })),
                value: null,
            },
            {
                key: 'range',
                label: 'Finished',
                kind: 'select',
                options: [
                    { value: '1h', label: 'Last hour', count: null },
                    { value: '24h', label: 'Last 24 hours', count: null },
                    { value: '7d', label: 'Last 7 days', count: null },
                    { value: '30d', label: 'Last 30 days', count: null },
                ],
                value: null,
            },
        ],
        emptyState: { heading: 'No job attempts observed', body: 'Spinto records each job attempt a worker settles, from the moment it is installed in the worker’s application.' },
        recordKey: 'job',
        recordUrl: '/spinto/jobs/{key}',
    };
}
