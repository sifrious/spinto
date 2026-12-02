import { describe, expect, it } from 'vitest';
import type { WaitCondition } from '../../../contracts/spinto';
import { completedRun, waitingRun } from '../testing/fixtures';
import { waitFor } from './waits';

describe('waitFor', () => {
    it('derives a pending wait from the journal when the waits table has no row', () => {
        const detail = waitingRun();
        const wait = waitFor(detail.entries[4]!, detail.waits);

        expect(wait).toMatchObject({
            token: 'customers.1.approval',
            state: 'waiting',
            since: { state: 'value', value: '2026-12-02T03:22:09.379929Z' },
            timeoutAt: { state: 'value', value: '2026-12-09T03:22:09.379929Z' },
            resumedAt: { state: 'notYet' },
            from: 'journal',
        });
    });

    it('reads a resumed wait: scheduled timeout and actual resume', () => {
        const detail = completedRun();
        const wait = waitFor(detail.entries[4]!, detail.waits);

        expect(wait.state).toBe('resumed');
        expect(wait.timeoutAt).toEqual({ state: 'value', value: '2026-12-09T03:23:35.747124Z' });
        expect(wait.resumedAt).toEqual({ state: 'value', value: '2026-12-02T03:23:38.779667Z' });
    });

    it('reads a timed-out wait as having no resume', () => {
        const detail = completedRun();
        const entry = { ...detail.entries[4]!, timedOut: true };

        expect(waitFor(entry, []).state).toBe('timedOut');
        expect(waitFor(entry, []).resumedAt).toEqual({ state: 'none' });
    });

    it('prefers the waits table when it has the token', () => {
        const detail = waitingRun();
        const stored: WaitCondition = {
            token: 'customers.1.approval',
            kind: 'wait',
            entryId: { state: 'value', value: 'wait:customers.1.approval' },
            state: 'resumed',
            since: { state: 'value', value: '2026-12-02T03:22:09.379929Z' },
            timeoutAt: { state: 'value', value: '2026-12-09T03:22:09.379929Z' },
            resumedAt: { state: 'value', value: '2026-12-02T03:40:00Z' },
            provenance: detail.run.provenance,
        };

        expect(waitFor(detail.entries[4]!, [stored])).toMatchObject({ state: 'resumed', from: 'wait' });
    });
});
