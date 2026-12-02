import { describe, expect, it } from 'vitest';
import { completedRun, retryingRun, waitingRun } from '../components/workflows/testing/fixtures';
import { MAX_BACKOFF_MS, backoffDelay, contentKey, transitionsBetween } from './liveRun';

describe('contentKey', () => {
    it('ignores the read time and the elapsed duration, which move on every read', () => {
        const first = waitingRun();
        const second = waitingRun();

        second.run.durationMs += 5000;
        second.run.provenance.readAt = '2026-12-02T03:32:55.402347Z';
        second.entries.forEach((entry) => (entry.provenance.readAt = '2026-12-02T03:32:55.402347Z'));

        expect(contentKey(second)).toBe(contentKey(first));
    });

    it('changes when an entry appears', () => {
        const first = retryingRun();
        const second = retryingRun();

        second.entries.push({ ...second.entries[0]!, id: 'step:extra', index: 6 });

        expect(contentKey(second)).not.toBe(contentKey(first));
    });

    it('changes when an entry changes status or tries', () => {
        const first = retryingRun();
        const second = retryingRun();

        second.entries[5]!.tries = 2;

        expect(contentKey(second)).not.toBe(contentKey(first));
    });

    it('changes when the run ends', () => {
        expect(contentKey(completedRun())).not.toBe(contentKey(retryingRun()));
    });
});

describe('transitionsBetween', () => {
    it('reports nothing for an unchanged refresh', () => {
        const transitions = transitionsBetween(waitingRun(), waitingRun());

        expect(transitions.entries.size).toBe(0);
        expect(transitions.run).toBe(false);
    });

    it('reports entries that appeared or changed, and the run moving on', () => {
        const transitions = transitionsBetween(retryingRun(), completedRun());

        expect([...transitions.entries]).toEqual(
            expect.arrayContaining(['step:provision workspace', 'step:build welcome pack', 'sleep:cooling-off period', 'step:send welcome email', 'run:end']),
        );
        expect(transitions.entries.has('step:validate customer')).toBe(false);
        expect(transitions.run).toBe(true);
    });
});

describe('backoffDelay', () => {
    it('polls at the interval while refreshes succeed', () => {
        expect(backoffDelay(0, 5000)).toBe(5000);
    });

    it('doubles after each failure, up to a minute', () => {
        expect(backoffDelay(1, 5000)).toBe(10_000);
        expect(backoffDelay(2, 5000)).toBe(20_000);
        expect(backoffDelay(10, 5000)).toBe(MAX_BACKOFF_MS);
    });
});
