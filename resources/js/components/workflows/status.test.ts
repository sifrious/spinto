import { describe, expect, it } from 'vitest';
import { activityLabel, entryStateLabel, entryTone, hasEnded, kindLabel, statusLabel, toneFor, toneForActivity } from './status';
import { retryingRun, waitingRun } from './testing/fixtures';

describe('toneFor', () => {
    it('gives every status one tone', () => {
        expect(toneFor('completed')).toBe('success');
        expect(toneFor('failed')).toBe('danger');
        expect(toneFor('running')).toBe('info');
        expect(toneFor('waiting')).toBe('info');
        expect(toneFor('pending')).toBe('info');
        expect(toneFor('cancelled')).toBe('neutral');
        expect(toneFor('unrecognized')).toBe('neutral');
        expect(toneFor(null)).toBe('neutral');
    });

    it('warns while a step waits out its backoff', () => {
        expect(toneFor('waiting', 'retryScheduled')).toBe('warning');
        expect(toneForActivity('retryScheduled')).toBe('warning');
        expect(toneForActivity('awaitingResume')).toBe('info');
    });
});

describe('labels', () => {
    it('shows the raw value of a status it does not recognize', () => {
        expect(statusLabel('unrecognized', 'paused')).toBe('paused');
        expect(statusLabel('completed', 'completed')).toBe('completed');
        expect(kindLabel('unrecognized', 'signal')).toBe('signal');
    });

    it('says what a run is doing', () => {
        expect(activityLabel('awaitingResume')).toBe('awaiting resume');
        expect(activityLabel('retryScheduled')).toBe('retry scheduled');
    });

    it('knows which statuses have ended', () => {
        expect(hasEnded('completed')).toBe(true);
        expect(hasEnded('failed')).toBe(true);
        expect(hasEnded('cancelled')).toBe(true);
        expect(hasEnded('waiting')).toBe(false);
        expect(hasEnded('unrecognized')).toBe(false);
    });
});

describe('entry state', () => {
    it('reads a pending step with an error as a scheduled retry', () => {
        const provision = retryingRun().entries[5]!;

        expect(entryStateLabel(provision)).toBe('retry scheduled');
        expect(entryTone(provision)).toBe('warning');
    });

    it('reads a pending wait as waiting', () => {
        const approval = waitingRun().entries[4]!;

        expect(entryStateLabel(approval)).toBe('waiting');
        expect(entryTone(approval)).toBe('info');
    });

    it('reads a timed-out wait as timed out', () => {
        const approval = { ...waitingRun().entries[4]!, status: 'completed' as const, statusRaw: 'completed', timedOut: true };

        expect(entryStateLabel(approval)).toBe('timed out');
        expect(entryTone(approval)).toBe('warning');
    });
});
