/*
 * Development-only previews of the sections whose records haven't merged yet: the worker list and a run's attempt
 * tree, drawn from hand-built records in the observation contract's shape. They show the design; they prove nothing
 * about what Spinto observes, and no page in the crate renders them.
 */
import { Callout } from '@fluxui-dev/react';
import { BeakerIcon } from '@fluxui-dev/react/icons';
import { AttemptWaterfall } from '../../components/traces/AttemptWaterfall';
import { advance, attempt, readAt, run, tree } from '../../components/traces/testing';
import type { AttemptTree } from '../../components/traces/types';
import { PageHeader } from '../../components/ui';
import { WorkersTable } from '../../components/workers/Workers';
import { table, workers } from '../../components/workers/testing';

function DesignNote() {
    return (
        <Callout variant="secondary" icon={BeakerIcon} heading="Design preview" className="mb-6">
            <Callout.Text>Hand-built records in the shape of the observation contract. Nothing here was read from an application.</Callout.Text>
        </Callout>
    );
}

export function WorkersDesign() {
    return (
        <>
            <PageHeader title="Workers" description="Queue worker processes that checked in with Spinto, and when each last did." />
            <DesignNote />
            <WorkersTable table={table} workers={workers} cloud={{ state: 'unsupported', reason: 'the application isn’t on Laravel Cloud' }} />
        </>
    );
}

/** Job attempt 1 is cut short by a stopped worker; attempt 2 retries the failed step and finishes the run. */
const attemptTree: AttemptTree = tree({
    jobAttempts: [
        {
            attempt: {
                state: 'value',
                value: attempt(1, {
                    outcome: { state: 'value', value: 'failed' },
                    finishedAt: { state: 'value', value: '2026-12-02T10:00:06Z' },
                    durationMs: { state: 'value', value: 6_000 },
                    error: { state: 'value', value: { firstLine: 'provisioning API timed out after 5s', message: 'provisioning API timed out after 5s' } },
                }),
            },
            advances: [
                advance({
                    outcome: { state: 'value', value: 'retry scheduled' },
                    startedAt: { state: 'value', value: '2026-12-02T10:00:00.2Z' },
                    finishedAt: { state: 'value', value: '2026-12-02T10:00:05.9Z' },
                    durationMs: { state: 'value', value: 5_700 },
                    tries: [
                        { ...advance().tries[0]!, startedAt: { state: 'value', value: '2026-12-02T10:00:00.3Z' }, finishedAt: { state: 'value', value: '2026-12-02T10:00:00.8Z' }, durationMs: { state: 'value', value: 500 } },
                        {
                            entryId: 'step:provision account',
                            name: 'provision account',
                            attempt: 1,
                            outcome: { state: 'value', value: 'failed' },
                            startedAt: { state: 'value', value: '2026-12-02T10:00:00.8Z' },
                            finishedAt: { state: 'value', value: '2026-12-02T10:00:05.8Z' },
                            durationMs: { state: 'value', value: 5_000 },
                            error: { state: 'value', value: { firstLine: 'provisioning API timed out after 5s', message: 'provisioning API timed out after 5s' } },
                        },
                    ],
                }),
            ],
        },
        {
            attempt: { state: 'value', value: attempt(2, { finishedAt: { state: 'value', value: '2026-12-02T10:00:21Z' }, durationMs: { state: 'value', value: 9_000 } }) },
            advances: [
                advance({
                    startedAt: { state: 'value', value: '2026-12-02T10:00:12.2Z' },
                    finishedAt: { state: 'value', value: '2026-12-02T10:00:20.8Z' },
                    durationMs: { state: 'value', value: 8_600 },
                    tries: [
                        {
                            entryId: 'step:provision account',
                            name: 'provision account',
                            attempt: 2,
                            outcome: { state: 'value', value: 'succeeded' },
                            startedAt: { state: 'value', value: '2026-12-02T10:00:12.3Z' },
                            finishedAt: { state: 'value', value: '2026-12-02T10:00:14.1Z' },
                            durationMs: { state: 'value', value: 1_800 },
                            error: { state: 'none' },
                        },
                        {
                            entryId: 'step:build welcome pack',
                            name: 'build welcome pack',
                            attempt: 1,
                            outcome: { state: 'value', value: 'succeeded' },
                            startedAt: { state: 'value', value: '2026-12-02T10:00:14.2Z' },
                            finishedAt: { state: 'value', value: '2026-12-02T10:00:20.7Z' },
                            durationMs: { state: 'value', value: 6_500 },
                            error: { state: 'none' },
                        },
                    ],
                }),
            ],
        },
    ],
    gaps: ['Between 10:00:06 and 10:00:12 the run waited for its retry; no job ran.'],
});

export function AttemptTreeDesign() {
    return (
        <>
            <PageHeader title="Attempt tree" description="A run’s job attempts, the advances inside them and the step tries inside those, on one time axis." />
            <DesignNote />
            <AttemptWaterfall tree={attemptTree} readAt={readAt} entryHref={(entry) => `/spinto/runs/${run}?entry=${encodeURIComponent(entry)}`} />
        </>
    );
}
