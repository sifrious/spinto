import { describe, expect, it } from 'vitest';
import { entryBar } from './bars';
import { completedRun, retryingRun, waitingRun } from './testing/fixtures';

const entry = (detail: ReturnType<typeof completedRun>, id: string) => detail.entries.find((candidate) => candidate.id === id)!;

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

        expect(bar.caption).toBe('15.1 s across 3 tries, including the backoff waits between them');
    });

    it('draws a scheduled retry as scheduled, from the read time to wake_at', () => {
        const detail = retryingRun();
        const now = Date.parse('2026-12-02T03:58:27.702Z');
        const bar = entryBar(entry(detail, 'step:provision workspace'), detail.run.provenance.readAt, now);

        expect(bar.segments.map((segment) => segment.variant)).toEqual(['waiting', 'scheduled']);
        expect(bar.segments[1]).toMatchObject({ from: detail.run.provenance.readAt, to: '2026-12-02T03:58:31.702483Z', tone: 'warning' });
        expect(bar.caption).toBe('Try 2 scheduled in 4 s');
    });

    it('says when a scheduled retry is overdue instead of pretending it ran', () => {
        const detail = retryingRun();
        const bar = entryBar(entry(detail, 'step:provision workspace'), detail.run.provenance.readAt, Date.parse('2026-12-02T03:58:33.703Z'));

        expect(bar.caption).toBe('Try 2 scheduled (was due 2 s ago)');
    });

    it('compares a sleep with its scheduled wake', () => {
        const detail = completedRun();
        const bar = entryBar(entry(detail, 'sleep:cooling-off period'), detail.run.provenance.readAt, Date.now());

        expect(bar.segments[0]).toMatchObject({ variant: 'waiting' });
        // Woke 55 ms after its scheduled time: too little to mention.
        expect(bar.caption).toBe('Slept 10.0 s of a scheduled 10.0 s');
    });

    it('says when a sleep woke noticeably late', () => {
        const detail = completedRun();
        const sleep = { ...entry(detail, 'sleep:cooling-off period'), finishedAt: { state: 'value' as const, value: '2026-12-02T03:58:56.832481Z' } };

        expect(entryBar(sleep, detail.run.provenance.readAt, Date.now()).caption).toBe('Slept 12.0 s of a scheduled 10.0 s, woke 2.0 s after its scheduled time');
    });

    it('compares a resumed wait with its timeout', () => {
        const detail = completedRun();
        const bar = entryBar(entry(detail, 'wait:customers.1.approval'), detail.run.provenance.readAt, Date.now());

        expect(bar.caption).toBe('Resumed after 1.0 s, before its 7 d 0 h timeout');
    });

    it('draws a pending wait up to the read time and its timeout as scheduled', () => {
        const detail = waitingRun();
        const now = Date.parse(detail.run.provenance.readAt);
        const bar = entryBar(entry(detail, 'wait:customers.3.approval'), detail.run.provenance.readAt, now);

        expect(bar.segments.map((segment) => [segment.variant, segment.open ?? false])).toEqual([
            ['waiting', true],
            ['scheduled', false],
        ]);
        expect(bar.caption).toBe('Waiting 1 m 10 s so far; times out in 6 d 23 h');
    });

    it('says a timed-out wait timed out', () => {
        const detail = completedRun();
        const wait = { ...entry(detail, 'wait:customers.1.approval'), timedOut: true };

        expect(entryBar(wait, detail.run.provenance.readAt, Date.now()).caption).toBe('Timed out after 1.0 s');
    });
});
