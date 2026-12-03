import { describe, expect, it } from 'vitest';
import type { WaitCondition } from '../../../contracts/spinto';
import { completedRun, retryingRun, waitingRun } from '../testing/fixtures';
import { waitFor } from './waits';

/** The approval's timeout: seven days after the run reached it, to the microsecond. */
const later = (at: string) => at.replace(/^\d{4}-\d\d-\d\d/, (day) => new Date(Date.parse(day) + 7 * 86_400_000).toISOString().slice(0, 10));

describe('waitFor', () => {
    it('reads a pending wait from the waits table, which holds the token while the run owns it', () => {
        const detail = waitingRun();

        expect(waitFor(detail.entries[4]!, detail.waits)).toMatchObject({
            token: 'customers.3.approval',
            state: 'waiting',
            since: { state: 'value', value: detail.entries[4]!.startedAt },
            timeoutAt: { state: 'value', value: later(detail.entries[4]!.startedAt) },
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
            since: { state: 'value', value: detail.entries[4]!.startedAt },
            timeoutAt: { state: 'value', value: later(detail.entries[4]!.startedAt) },
            resumedAt: { state: 'notYet' },
            from: 'journal',
        });
    });

    it('reads a resumed wait: scheduled timeout and actual resume', () => {
        const detail = retryingRun();
        const wait = waitFor(detail.entries[4]!, detail.waits);

        expect(wait.state).toBe('resumed');
        expect(wait.timeoutAt).toEqual({ state: 'value', value: later(detail.entries[4]!.startedAt) });
        expect(wait.resumedAt).toEqual(detail.waits[0]!.resumedAt);
    });

    it('keeps a resume time the store no longer has as unavailable, with its reason', () => {
        const detail = completedRun();
        const wait = waitFor(detail.entries[4]!, detail.waits);

        expect(wait.state).toBe('resumed');
        expect(wait.resumedAt).toMatchObject({ state: 'unavailable', reason: expect.stringContaining('deletes a run') });
    });

    it('reads a timed-out wait as having no resume', () => {
        const detail = completedRun();
        const entry = { ...detail.entries[4]!, endedBy: { state: 'value' as const, value: 'timedOut' as const } };

        expect(waitFor(entry, []).state).toBe('timedOut');
        expect(waitFor(entry, []).resumedAt).toEqual({ state: 'none' });
    });

    it('never reads a wait as resumed when the store no longer says', () => {
        const unavailable = { state: 'unavailable' as const, reason: 'the store deleted it' };
        const entry = { ...completedRun().entries[4]!, endedBy: unavailable, timedOut: undefined };

        expect(waitFor(entry, [])).toMatchObject({ state: 'unknown', resumedAt: unavailable });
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
