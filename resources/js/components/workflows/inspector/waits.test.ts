import { describe, expect, it } from 'vitest';
import type { WaitCondition } from '../../../contracts/spinto';
import { completedRun, retryingRun, waitingRun } from '../testing/fixtures';
import { waitFor } from './waits';

describe('waitFor', () => {
    it('reads a pending wait from the waits table, which holds the token while the run owns it', () => {
        const detail = waitingRun();

        expect(waitFor(detail.entries[4]!, detail.waits)).toMatchObject({
            token: 'customers.3.approval',
            state: 'waiting',
            since: { state: 'value', value: '2026-12-02T03:58:25.67658Z' },
            timeoutAt: { state: 'value', value: '2026-12-09T03:58:25.67658Z' },
            resumedAt: { state: 'notYet' },
            from: 'wait',
            source: 'workflowStore',
        });
    });

    it('derives a pending wait from the journal when the waits table has no row', () => {
        const detail = waitingRun();

        expect(waitFor(detail.entries[4]!, [])).toMatchObject({
            token: 'customers.3.approval',
            state: 'waiting',
            since: { state: 'value', value: '2026-12-02T03:58:25.67658Z' },
            timeoutAt: { state: 'value', value: '2026-12-09T03:58:25.67658Z' },
            resumedAt: { state: 'notYet' },
            from: 'journal',
        });
    });

    it('reads a resumed wait: scheduled timeout and actual resume', () => {
        const detail = retryingRun();
        const wait = waitFor(detail.entries[4]!, detail.waits);

        expect(wait.state).toBe('resumed');
        expect(wait.timeoutAt).toEqual({ state: 'value', value: '2026-12-09T03:58:25.668275Z' });
        expect(wait.resumedAt).toEqual({ state: 'value', value: '2026-12-02T03:58:25.910587Z' });
    });

    it('keeps a resume time the store no longer has as unavailable, with its reason', () => {
        const detail = completedRun();
        const wait = waitFor(detail.entries[4]!, detail.waits);

        expect(wait.state).toBe('resumed');
        expect(wait.resumedAt).toMatchObject({ state: 'unavailable', reason: expect.stringContaining('deletes a run') });
    });

    it('reads a timed-out wait as having no resume', () => {
        const detail = completedRun();
        const entry = { ...detail.entries[4]!, timedOut: true };

        expect(waitFor(entry, []).state).toBe('timedOut');
        expect(waitFor(entry, []).resumedAt).toEqual({ state: 'none' });
    });

    it('reads a wait the run abandoned as abandoned, with no timeout or resume', () => {
        const detail = completedRun();
        const entry = { ...detail.entries[4]!, status: 'abandoned' as const, finishedAt: { state: 'none' as const }, wakeAt: { state: 'none' as const } };

        expect(waitFor(entry, [])).toMatchObject({ state: 'abandoned', timeoutAt: { state: 'none' }, resumedAt: { state: 'none' } });
    });

    it('prefers the waits table when it has the token', () => {
        const detail = waitingRun();
        const stored: WaitCondition = {
            ...detail.waits[0]!,
            state: 'resumed',
            resumedAt: { state: 'value', value: '2026-12-02T04:10:00Z' },
        };

        expect(waitFor(detail.entries[4]!, [stored])).toMatchObject({ state: 'resumed', from: 'wait' });
    });
});
