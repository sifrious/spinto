import { describe, expect, it } from 'vitest';
import { describeStatus, toneFor } from '../ui';
import { entryState, formatTries, hasEnded, kindLabel, upcomingWake } from './status';
import { retryingRun, waitingRun } from './testing/fixtures';

describe('labels', () => {
    it('shows the raw value of a kind it does not recognize', () => {
        expect(kindLabel('unrecognized', 'signal')).toBe('signal');
        expect(kindLabel('unrecognized')).toBe('entry');
        expect(kindLabel('frontier')).toBe('next');
    });

    it('counts tries', () => {
        expect(formatTries(1)).toBe('1 try');
        expect(formatTries(3)).toBe('3 tries');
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

        expect(entryState(provision)).toBe('retryScheduled');
        expect(toneFor(entryState(provision))).toBe('warning');
        expect(describeStatus({ status: entryState(provision) }).label).toBe('Retry scheduled');
    });

    it('reads a pending step without an error as pending, and a pending sleep as sleeping', () => {
        const provision = { ...retryingRun().entries[5]!, error: { state: 'none' as const } };
        const sleep = { ...provision, kind: 'sleep' as const };

        expect(entryState(provision)).toBe('pending');
        expect(entryState(sleep)).toBe('sleeping');
        expect(toneFor(entryState(sleep))).toBe('info');
    });

    it('reads a pending wait as waiting', () => {
        const approval = waitingRun().entries[4]!;

        expect(entryState(approval)).toBe('waiting');
        expect(toneFor(entryState(approval))).toBe('info');
    });

    it('reads a timed-out wait as timed out', () => {
        const approval = { ...waitingRun().entries[4]!, status: 'completed' as const, statusRaw: 'completed', endedBy: { state: 'value' as const, value: 'timedOut' as const } };

        expect(entryState(approval)).toBe('timedOut');
        expect(toneFor(entryState(approval))).toBe('warning');
        expect(describeStatus({ status: entryState(approval) }).label).toBe('Timed out');
    });

    it('shows the raw value of a status it does not recognize', () => {
        const approval = { ...waitingRun().entries[4]!, status: 'unrecognized' as const, statusRaw: 'paused' };

        expect(describeStatus({ status: entryState(approval), raw: approval.statusRaw }).label).toBe('paused');
        expect(toneFor(entryState(approval))).toBe('neutral');
    });
});

describe('upcomingWake', () => {
    const wakeAt = { state: 'value' as const, value: '2026-12-02T03:58:31.702483Z' };

    it('shows the wake a waiting run is waiting for', () => {
        expect(upcomingWake({ wakeAt, activity: 'retryScheduled', status: 'waiting' })).toBe('2026-12-02T03:58:31.702483Z');
    });

    it('hides the previous schedule while a worker runs the run, or once it has ended', () => {
        expect(upcomingWake({ wakeAt, activity: 'running', status: 'running' })).toBeNull();
        expect(upcomingWake({ wakeAt, activity: 'finished', status: 'completed' })).toBeNull();
        expect(upcomingWake({ wakeAt: { state: 'none' }, activity: 'sleeping', status: 'waiting' })).toBeNull();
    });
});
