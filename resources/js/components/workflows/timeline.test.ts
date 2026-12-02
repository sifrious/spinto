import { describe, expect, it } from 'vitest';
import type { RunDetail } from '../../contracts/spinto';
import { completedRun, into, retryingRun, waitingRun } from './testing/fixtures';
import { GAP_THRESHOLD_MS, groupTimeline, isScheduled, runSpan, timelineEntryIds } from './timeline';

const later = (at: string, ms: number) => new Date(Date.parse(at) + ms).toISOString();

/**
 * The completed run as if a worker had died during `entryId`'s first try: everything from that
 * entry on is recorded `ms` later. The real fixtures have no such stretch.
 */
function delayedFrom(detail: RunDetail, entryId: string, ms: number): RunDetail {
    // Compared as strings: the stored times carry microseconds, which Date.parse drops.
    const from = detail.entries.find((entry) => entry.id === entryId)!.startedAt;
    const shift = (at: string) => (at >= from ? later(at, ms) : at);

    detail.timeline = detail.timeline.map((event) => ({ ...event, at: shift(event.at) }));
    detail.entries = detail.entries.map((entry) => ({
        ...entry,
        startedAt: shift(entry.startedAt),
        finishedAt: entry.finishedAt.state === 'value' ? { state: 'value', value: shift(entry.finishedAt.value) } : entry.finishedAt,
        wakeAt: entry.wakeAt.state === 'value' ? { state: 'value', value: shift(entry.wakeAt.value) } : entry.wakeAt,
    }));

    if (detail.run.finishedAt.state === 'value') detail.run.finishedAt = { state: 'value', value: shift(detail.run.finishedAt.value) };

    detail.run.provenance.readAt = shift(detail.run.provenance.readAt);

    return detail;
}

describe('groupTimeline', () => {
    it('groups events by entry in the order the run reached them, with run events at the ends', () => {
        const items = groupTimeline(completedRun());
        const keys = items.filter((item) => item.type !== 'gap').map((item) => item.key);

        expect(keys[0]).toBe('run:0');
        expect(keys.filter((key) => !key.startsWith('run:'))).toEqual(completedRun().entries.map((entry) => entry.id));
        expect(keys[keys.length - 1]).toBe(`run:${completedRun().timeline.at(-1)!.seq}`);
    });

    it('keeps each parallel entry together even though their events interleave', () => {
        const items = groupTimeline(completedRun());
        const billing = items.find((item) => item.key === 'step:create billing profile');

        expect(billing?.type).toBe('entry');
        expect(billing?.type === 'entry' && billing.events.map((event) => event.seq)).toEqual([5, 7]);
    });

    it('shows the unrecorded stretch before a step that a stopped worker left behind', () => {
        expect(groupTimeline(completedRun()).some((item) => item.type === 'gap')).toBe(false);

        const detail = delayedFrom(completedRun(), 'step:build welcome pack', 62516);
        const gaps = groupTimeline(detail).filter((item) => item.type === 'gap');
        const entry = (id: string) => detail.entries.find((candidate) => candidate.id === id)!;

        // build welcome pack's recorded try began 62.5 s after provision workspace ended.
        expect(gaps).toHaveLength(1);
        expect(gaps[0]).toMatchObject({ type: 'gap', from: (entry('step:provision workspace').finishedAt as { value: string }).value, to: entry('step:build welcome pack').startedAt });
        expect(gaps[0]!.type === 'gap' && Math.abs(gaps[0]!.ms - 62516)).toBeLessThan(10);
    });

    it('treats a sleep or wait in progress as busy, not as a gap', () => {
        const items = groupTimeline(waitingRun());
        const gaps = items.filter((item) => item.type === 'gap');

        // The wait has run for 70 s by the read; that is the run waiting, not a stretch with no record.
        expect(gaps).toHaveLength(0);
        expect(items.filter((item) => item.type === 'entry').at(-1)?.key).toBe('wait:customers.3.approval');
    });

    it('ends a pending entry at the read time', () => {
        const detail = waitingRun();
        const approval = groupTimeline(detail).find((item) => item.key === 'wait:customers.3.approval');

        expect(approval?.type === 'entry' && approval.end).toBe(detail.run.provenance.readAt);
    });

    it('keeps scheduled events with their entry and never counts them as having happened', () => {
        const detail = retryingRun();
        const provision = groupTimeline(detail).find((item) => item.key === 'step:provision workspace');

        expect(provision?.type === 'entry' && provision.start).toBe(provision?.type === 'entry' && provision.entry.startedAt);
        expect(provision?.type === 'entry' && provision.events.map((event) => isScheduled(event, detail.run.provenance.readAt))).toEqual([false, true]);
    });

    it('treats any event after the read time as scheduled', () => {
        const detail = completedRun();
        const event = detail.timeline[3]!;

        expect(isScheduled(event, into(detail, -5))).toBe(true);
        expect(isScheduled(event, into(detail, 35))).toBe(false);
    });

    it('lists entries in timeline order for the keyboard', () => {
        expect(timelineEntryIds(groupTimeline(completedRun()))).toEqual(completedRun().entries.map((entry) => entry.id));
    });

    it('shows an entry with no events of its own rather than dropping it', () => {
        const detail = completedRun();

        detail.timeline = detail.timeline.filter((event) => event.entryId !== 'step:send welcome email');

        expect(groupTimeline(detail).some((item) => item.key === 'step:send welcome email')).toBe(true);
    });

    it('uses a threshold that ignores job pickup', () => {
        expect(GAP_THRESHOLD_MS).toBeGreaterThan(3100);
    });
});

describe('runSpan', () => {
    it('spans a finished run from creation to finish', () => {
        const { run } = completedRun();

        expect(runSpan(completedRun())).toEqual({ start: run.createdAt, end: (run.finishedAt as { value: string }).value });
    });

    it('spans an unfinished run until the store was read', () => {
        expect(runSpan(waitingRun()).end).toBe(waitingRun().run.provenance.readAt);
    });
});
