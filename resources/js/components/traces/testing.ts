import type { Known } from '../../contracts/spinto';
import type { AttemptTree, JobAttempt, TraceLink, TreeAdvance } from './types';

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
