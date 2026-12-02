import { describe, expect, it } from 'vitest';
import { entryBar } from './bars';
import { formatDuration } from '../ui';
import { completedRun, retryingRun, waitingRun } from './testing/fixtures';

const entry = (detail: ReturnType<typeof completedRun>, id: string) => detail.entries.find((candidate) => candidate.id === id)!;
const wake = ({ wakeAt }: ReturnType<typeof entry>) => (wakeAt.state === 'value' ? wakeAt.value : '');

describe('entryBar', () => {
    it('draws a one-try step as work, with no caption beyond its duration', () => {
        const detail = completedRun();
        const bar = entryBar(entry(detail, 'step:validate customer'), detail.run.provenance.readAt, Date.now());

        expect(bar.segments).toHaveLength(1);
        expect(bar.segments[0]).toMatchObject({ variant: 'work', tone: 'success' });
        expect(bar.caption).toBeNull();
    });

    it('says a retried step spans its backoff waits', () => {
        const detail = completedRun();
        const bar = entryBar(entry(detail, 'step:provision workspace'), detail.run.provenance.readAt, Date.now());

        const provision = entry(detail, 'step:provision workspace');

        expect(bar.caption).toBe(`${formatDuration(provision.durationMs.state === 'value' ? provision.durationMs.value : 0)} across 3 tries, including the backoff waits between them`);
    });

    it('draws a scheduled retry as scheduled, from the read time to wake_at', () => {
        const detail = retryingRun();
        const retryAt = wake(entry(detail, 'step:provision workspace'));
        const now = Date.parse(retryAt) - 30_000;
        const bar = entryBar(entry(detail, 'step:provision workspace'), detail.run.provenance.readAt, now);

        expect(bar.segments.map((segment) => segment.variant)).toEqual(['waiting', 'scheduled']);
        expect(bar.segments[1]).toMatchObject({ from: detail.run.provenance.readAt, to: retryAt, tone: 'warning' });
        expect(bar.caption).toBe('Try 2 scheduled in 30 seconds');
    });

    it('says when a scheduled retry is overdue instead of pretending it ran', () => {
        const detail = retryingRun();
        const bar = entryBar(entry(detail, 'step:provision workspace'), detail.run.provenance.readAt, Date.parse(wake(entry(detail, 'step:provision workspace'))) + 13_000);

        expect(bar.caption).toBe('Try 2 scheduled (was due 13 seconds ago)');
    });

    it('compares a sleep with its scheduled wake', () => {
        const detail = completedRun();
        const bar = entryBar(entry(detail, 'sleep:cooling-off period'), detail.run.provenance.readAt, Date.now());

        expect(bar.segments[0]).toMatchObject({ variant: 'waiting' });
        // Woke some 50 ms after its scheduled time: too little to mention.
        expect(bar.caption).toBe('Slept 10.0s of a scheduled 10.0s');
    });

    it('says when a sleep woke noticeably late', () => {
        const detail = completedRun();
        const slept = entry(detail, 'sleep:cooling-off period');
        const sleep = { ...slept, finishedAt: { state: 'value' as const, value: new Date(Date.parse(wake(slept)) + 2_000).toISOString() } };

        expect(entryBar(sleep, detail.run.provenance.readAt, Date.now()).caption).toBe('Slept 12.0s of a scheduled 10.0s, woke 2.0s after its scheduled time');
    });

    it('compares a resumed wait with its timeout', () => {
        const detail = completedRun();
        const bar = entryBar(entry(detail, 'wait:customers.1.approval'), detail.run.provenance.readAt, Date.now());

        expect(bar.caption).toBe('Resumed after 1.0s, before its 7d 0h timeout');
    });

    it('draws a pending wait up to the read time and its timeout as scheduled', () => {
        const detail = waitingRun();
        const now = Date.parse(detail.run.provenance.readAt);
        const bar = entryBar(entry(detail, 'wait:customers.3.approval'), detail.run.provenance.readAt, now);

        expect(bar.segments.map((segment) => [segment.variant, segment.open ?? false])).toEqual([
            ['waiting', true],
            ['scheduled', false],
        ]);
        expect(bar.caption).toBe('Waiting 1m 10s so far; times out in 6 days');
    });

    it('draws an abandoned wait up to the run\'s end, with nothing scheduled', () => {
        const detail = waitingRun();
        const wait = {
            ...entry(detail, 'wait:customers.3.approval'),
            status: 'abandoned' as const,
            wakeAt: { state: 'none' as const },
            durationMs: { state: 'value' as const, value: 617_000 },
        };
        const bar = entryBar(wait, detail.run.provenance.readAt, Date.parse(detail.run.provenance.readAt));

        expect(bar.segments).toEqual([
            { from: wait.startedAt, to: new Date(Date.parse(wait.startedAt) + 617_000).toISOString(), variant: 'waiting', tone: 'neutral', label: '10m 17s' },
        ]);
        expect(bar.caption).toBe('Abandoned: pending 10m 17s, until the run ended');
    });

    it('says a timed-out wait timed out', () => {
        const detail = completedRun();
        const wait = { ...entry(detail, 'wait:customers.1.approval'), endedBy: { state: 'value' as const, value: 'timedOut' as const } };

        expect(entryBar(wait, detail.run.provenance.readAt, Date.now()).caption).toMatch(/^Timed out after \d/);
    });

    it('doesn’t say how a purged wait ended when the store no longer does', () => {
        const detail = completedRun();
        const wait = { ...entry(detail, 'wait:customers.1.approval'), endedBy: { state: 'unavailable' as const, reason: 'the store deleted it' }, timedOut: undefined };
        const bar = entryBar(wait, detail.run.provenance.readAt, Date.now());

        expect(bar.caption).toMatch(/^Ended after .*; whether it was resumed or timed out isn’t known$/);
        expect(bar.segments.map((segment) => segment.tone)).toEqual(['info']);
    });
});
