import { describe, expect, it } from 'vitest';
import { lastRecorded, replayStops, runAt } from './replay';
import { completedRun, failedRun } from './testing/fixtures';

const at = (iso: string) => Date.parse(iso);

describe('a replay of a run (SPEC R90)', () => {
    it('stops only at recorded times: the run’s creation, each event, and its end', () => {
        const detail = completedRun();
        const stops = replayStops(detail);

        expect(stops[0]).toBe(at(detail.run.createdAt));
        expect(stops.at(-1)).toBe(at('2026-12-02T03:58:54.890699Z'));
        expect(stops).toEqual([...new Set(stops)].sort((a, b) => a - b));
        expect(stops.slice(1, -1).every((stop) => detail.timeline.some((event) => event.kind !== 'scheduled' && at(event.at) === stop))).toBe(true);
    });

    it('starts with nothing reached and the next step unknown', () => {
        const detail = completedRun();
        const start = runAt(detail, at(detail.run.createdAt));

        expect(start.entries).toEqual([]);
        expect(start.run.status).toBe('pending');
        expect(start.graph.nodes.map((node) => node.id)).toEqual(['run:start', 'run:frontier']);
        expect(start.graph.edges).toEqual([{ from: 'run:start', to: 'run:frontier', kind: 'observedSequence' }]);
        expect(start.timeline.map((event) => event.kind)).toEqual(['runCreated']);
    });

    it('shows a step as running from its reach to its finish, without its later tries, ending or output', () => {
        const detail = completedRun();
        const moment = runAt(detail, at('2026-12-02T03:58:30Z'));
        const provision = moment.entries.find((entry) => entry.id === 'step:provision workspace')!;

        expect(moment.entries.map((entry) => entry.id)).not.toContain('step:build welcome pack');
        expect(provision).toMatchObject({ status: 'pending', tries: 1, finishedAt: { state: 'notYet' }, output: { state: 'notYet' }, error: { state: 'notYet' } });
        expect(moment.entries.find((entry) => entry.id === 'wait:customers.1.approval')!.status).toBe('completed');
        expect(moment.run).toMatchObject({ status: 'running', finishedAt: { state: 'notYet' } });
        expect(moment.run.provenance.readAt).toBe('2026-12-02T03:58:30.000Z');
        expect(moment.timeline.every((event) => at(event.at) <= at('2026-12-02T03:58:30Z'))).toBe(true);

        const frontier = moment.graph.nodes.at(-1)!;

        expect(frontier).toMatchObject({ id: 'run:frontier', kind: 'frontier' });
        expect(moment.graph.nodes.find((node) => node.id === 'step:provision workspace')!.status).toBe('pending');
        expect(moment.graph.edges).toContainEqual({ from: 'step:provision workspace', to: 'run:frontier', kind: 'observedSequence' });
        expect(moment.graph.nodes.some((node) => node.id === 'run:end')).toBe(false);
    });

    it('says the run waits while a wait is open', () => {
        const waiting = runAt(completedRun(), at('2026-12-02T03:58:26Z'));

        expect(waiting.run.status).toBe('waiting');
        expect(waiting.graph.frontier.kind).toBe('suspended');
        expect(lastRecorded(completedRun(), at('2026-12-02T03:58:26Z'))?.label).toBe('Waiting for customers.1.approval');
    });

    it('doesn’t show a failure before it happened', () => {
        const detail = failedRun();
        const failing = detail.entries.find((entry) => entry.status === 'failed')!;
        const before = runAt(detail, at(failing.startedAt));

        expect(before.entries.find((entry) => entry.id === failing.id)).toMatchObject({ status: 'pending', error: { state: 'notYet' } });
        expect(before.error).toEqual({ state: 'notYet' });
        expect(before.run.status).not.toBe('failed');
    });

    it('is the run as read at its end', () => {
        const detail = completedRun();

        expect(runAt(detail, replayStops(detail).at(-1)!)).toBe(detail);
    });
});

