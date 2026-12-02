import { describe, expect, it } from 'vitest';
import { completedRun, retryingRun, waitingRun } from './testing/fixtures';
import { GAP_THRESHOLD_MS, groupTimeline, isScheduled, runSpan, timelineEntryIds } from './timeline';

describe('groupTimeline', () => {
    it('groups events by entry in the order the run reached them, with run events at the ends', () => {
        const items = groupTimeline(completedRun());
        const keys = items.filter((item) => item.type !== 'gap').map((item) => item.key);

        expect(keys[0]).toBe('run:0');
        expect(keys.slice(1, 10)).toEqual(completedRun().entries.map((entry) => entry.id));
        expect(keys[keys.length - 1]).toBe('run:19');
    });

    it('keeps each parallel entry together even though their events interleave', () => {
        const items = groupTimeline(completedRun());
        const billing = items.find((item) => item.key === 'step:create billing profile');

        expect(billing?.type).toBe('entry');
        expect(billing?.type === 'entry' && billing.events.map((event) => event.seq)).toEqual([5, 6]);
    });

    it('shows the unrecorded stretch before a step that a stopped worker left behind', () => {
        const gaps = groupTimeline(completedRun()).filter((item) => item.type === 'gap');

        // provision workspace ended 03:23:56.826; build welcome pack's recorded try began 03:24:59.342.
        expect(gaps).toHaveLength(1);
        expect(gaps[0]).toMatchObject({ type: 'gap', from: '2026-12-02T03:23:56.826071Z', to: '2026-12-02T03:24:59.342542Z' });
        expect(gaps[0]!.type === 'gap' && gaps[0]!.ms).toBe(62516);
    });

    it('treats a sleep or wait in progress as busy, not as a gap', () => {
        const items = groupTimeline(waitingRun());
        const gaps = items.filter((item) => item.type === 'gap');

        // The only gap is the 6.6 s before a worker first ran the run; none follows the pending wait.
        expect(gaps).toHaveLength(1);
        expect(gaps[0]).toMatchObject({ from: '2026-12-02T03:22:02.736504Z', to: '2026-12-02T03:22:09.361404Z' });
        expect(items[items.length - 1]?.key).toBe('wait:customers.1.approval');
    });

    it('ends a pending entry at the read time', () => {
        const detail = waitingRun();
        const approval = groupTimeline(detail).find((item) => item.key === 'wait:customers.1.approval');

        expect(approval?.type === 'entry' && approval.end).toBe(detail.run.provenance.readAt);
    });

    it('keeps scheduled events with their entry and never counts them as having happened', () => {
        const detail = retryingRun();
        const provision = groupTimeline(detail).find((item) => item.key === 'step:provision workspace');

        expect(provision?.type === 'entry' && provision.start).toBe('2026-12-02T03:23:38.780832Z');
        expect(provision?.type === 'entry' && provision.events.map((event) => isScheduled(event, detail.run.provenance.readAt))).toEqual([false, true]);
    });

    it('treats any event after the read time as scheduled', () => {
        const event = completedRun().timeline[3]!;

        expect(isScheduled(event, '2026-12-02T03:23:30Z')).toBe(true);
        expect(isScheduled(event, '2026-12-02T03:40:00Z')).toBe(false);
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
        expect(runSpan(completedRun())).toEqual({ start: '2026-12-02T03:23:32.707797Z', end: '2026-12-02T03:25:41.375677Z' });
    });

    it('spans an unfinished run until the store was read', () => {
        expect(runSpan(waitingRun()).end).toBe('2026-12-02T03:32:50.402347Z');
    });
});
