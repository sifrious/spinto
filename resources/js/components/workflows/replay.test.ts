import { describe, expect, it } from 'vitest';
import killedWorker from '../../../../tests/fixtures/observations.run.json';
import type { Entry, Known, RunDetail } from '../../contracts/spinto';
import { entryBar } from './bars';
import { lastRecorded, replayStops, runAt } from './replay';
import { checkedRun, completedRun, failedRun, into, waitingRun } from './testing/fixtures';

const at = (iso: string) => Date.parse(iso);

/** The time a `Known` holds. */
const valueOf = (known: Known<string>) => (known.state === 'value' ? known.value : '');

describe('a replay of a run (SPEC R90)', () => {
    it('stops only at recorded times: the run’s creation, each event, and its end', () => {
        const detail = completedRun();
        const stops = replayStops(detail);

        expect(stops[0]).toBe(at(detail.run.createdAt));
        expect(detail.run.finishedAt).toEqual({ state: 'value', value: expect.any(String) });
        expect(stops.at(-1)).toBe(at(valueOf(detail.run.finishedAt)));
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
        // Spinto didn't observe this run's tries.
        const detail = checkedRun();
        const during = new Date(at(detail.entries.find((entry) => entry.id === 'step:provision workspace')!.startedAt) + 3000).toISOString();
        const moment = runAt(detail, at(during));
        const provision = moment.entries.find((entry) => entry.id === 'step:provision workspace')!;

        expect(moment.entries.map((entry) => entry.id)).not.toContain('step:build welcome pack');
        expect(provision).toMatchObject({ status: 'pending', tries: 1, finishedAt: { state: 'notYet' }, output: { state: 'notYet' }, error: { state: 'notYet' } });
        expect(moment.entries.find((entry) => entry.id === 'wait:customers.1.approval')!.status).toBe('completed');
        expect(moment.run).toMatchObject({ status: 'running', finishedAt: { state: 'notYet' } });
        expect(moment.run.provenance.readAt).toBe(during);
        expect(moment.timeline.every((event) => at(event.at) <= at(during))).toBe(true);

        const frontier = moment.graph.nodes.at(-1)!;

        expect(frontier).toMatchObject({ id: 'run:frontier', kind: 'frontier' });
        expect(moment.graph.nodes.find((node) => node.id === 'step:provision workspace')!.status).toBe('pending');
        expect(moment.graph.edges).toContainEqual({ from: 'step:provision workspace', to: 'run:frontier', kind: 'observedSequence' });
        expect(moment.graph.nodes.some((node) => node.id === 'run:end')).toBe(false);
    });

    it('says the run waits while a wait is open', () => {
        const detail = checkedRun();
        const open = at(detail.entries.find((entry) => entry.kind === 'wait')!.startedAt) + 500;
        const waiting = runAt(detail, open);

        expect(waiting.run.status).toBe('waiting');
        expect(waiting.graph.frontier.kind).toBe('suspended');
        expect(lastRecorded(detail, open)?.label).toBe('Waiting for customers.1.approval');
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

const entryAt = (detail: RunDetail, id: string) => detail.entries.find((entry) => entry.id === id);

describe('a replay at the edges', () => {
    it('replays a run with no entries from its creation to its end', () => {
        const detail = completedRun();

        detail.entries = [];
        detail.timeline = detail.timeline.filter((event) => event.entryId === null);
        detail.graph = { ...detail.graph, nodes: detail.graph.nodes.filter((node) => node.entryIndex === null), edges: [{ from: 'run:start', to: 'run:end', kind: 'observedSequence' }] };

        const stops = replayStops(detail);
        const start = runAt(detail, stops[0]!);

        expect(stops[0]).toBe(at(detail.run.createdAt));
        expect(start.entries).toEqual([]);
        expect(start.graph.nodes.map((node) => node.id)).toEqual(['run:start', 'run:frontier']);
        expect(runAt(detail, stops.at(-1)!)).toBe(detail);
    });

    it('replays a run with one entry: before it, while it runs, and after it', () => {
        const detail = completedRun();
        const only = detail.entries[0]!;

        detail.entries = [only];
        detail.timeline = detail.timeline.filter((event) => event.entryId === null || event.entryId === only.id);
        detail.graph = { ...detail.graph, nodes: detail.graph.nodes.filter((node) => node.entryIndex === null || node.id === only.id) };

        expect(runAt(detail, at(only.startedAt) - 1).entries).toEqual([]);
        expect(entryAt(runAt(detail, at(only.startedAt)), only.id)?.status).toBe('pending');
        expect(entryAt(runAt(detail, at((only.finishedAt as { value: string }).value)), only.id)?.status).toBe('completed');
    });

    it('stops once at a time two events share, and shows both', () => {
        const detail = completedRun();
        const [billing, subdomain] = ['step:create billing profile', 'step:reserve subdomain'].map((id) => entryAt(detail, id)!) as [Entry, Entry];

        subdomain.startedAt = billing.startedAt;
        detail.timeline.filter((event) => event.entryId === subdomain.id && event.kind === 'entryReached').forEach((event) => (event.at = billing.startedAt));

        const stops = replayStops(detail);

        expect(stops.filter((stop) => stop === at(billing.startedAt))).toHaveLength(1);
        expect(runAt(detail, at(billing.startedAt)).entries.map((entry) => entry.id)).toEqual(expect.arrayContaining([billing.id, subdomain.id]));
    });

    it('replays an entry with no finish up to the read, keeping its timeout', () => {
        const detail = waitingRun();
        const wait = 'wait:customers.3.approval';
        const stops = replayStops(detail);

        expect(stops.at(-1)).toBe(at(detail.run.provenance.readAt));

        const before = runAt(detail, stops.at(-2)!);

        expect(entryAt(before, wait)).toMatchObject({ status: 'pending', wakeAt: { state: 'value', value: valueOf(entryAt(detail, wait)!.wakeAt) } });
        expect(before.run.status).toBe('waiting');
    });
});

describe('a frame holds only what was known at its moment', () => {
    it('shows an interrupted try as started until an observation showed its job attempt had ended', () => {
        const detail = structuredClone(killedWorker) as unknown as RunDetail;
        const cut = detail.timeline.find((event) => event.kind === 'tryInterrupted')!;

        // The job's next attempt started the step again.
        const again = cut.earlier!.until;

        const during = runAt(detail, at(cut.at) + 1000).timeline.find((event) => event.seq === cut.seq)!;

        expect(during).toMatchObject({ kind: 'tryStarted', label: 'Started build welcome pack (try 1)' });
        expect(during.detail).not.toContain('cut short');
        expect(lastRecorded(detail, at(cut.at) + 1000)?.label).toBe('Started build welcome pack (try 1)');

        const after = runAt(detail, at(again) + 1000).timeline.find((event) => event.seq === cut.seq)!;

        expect(after.kind).toBe('tryInterrupted');
    });

    it('shows an abandoned wait as waiting, with its real timeout, until the run ended', () => {
        const detail = waitingRun();
        const wait = entryAt(detail, 'wait:customers.3.approval')!;
        const reached = detail.timeline.find((event) => event.entryId === wait.id && event.kind === 'entryReached')!;
        const endedAt = into(detail, 34.5);
        const timeout = valueOf(wait.wakeAt);

        // As the reader reads a run cancelled while it waited.
        Object.assign(detail.run, { status: 'cancelled', statusRaw: 'cancelled', finishedAt: { state: 'value', value: endedAt } });
        Object.assign(wait, { status: 'abandoned', wakeAt: { state: 'none' }, lapsedWakeAt: timeout, durationMs: { state: 'value', value: at(endedAt) - at(wait.startedAt) } });
        detail.timeline = detail.timeline.filter((event) => event.kind !== 'scheduled');
        reached.earlier = { until: endedAt, kind: 'entryReached', label: reached.label, detail: reached.detail };
        reached.detail = 'Abandoned: the run ended while this entry was pending, so its scheduled time no longer applies.';

        const before = runAt(detail, at(into(detail, 24.5)));

        expect(entryAt(before, wait.id)).toMatchObject({ status: 'pending', wakeAt: { state: 'value', value: timeout } });
        expect(before.timeline.find((event) => event.seq === reached.seq)?.detail).toBe(`Times out at ${timeout}.`);
        expect(before.run.status).toBe('waiting');
        expect(runAt(detail, at(endedAt))).toBe(detail);
    });

    it('counts only the tries started by the moment, and shows a retry while it is ahead', () => {
        const detail = completedRun();
        const provision = entryAt(detail, 'step:provision workspace')!;
        const { startedAt: _, ...unseen } = provision.attempts[2]!;
        const failedTry = (number: number, finishedAt: string, retryAt: string) => ({
            number,
            outcome: 'failed' as const,
            error: { state: 'value' as const, value: { message: `503 on try ${number}`, firstLine: `503 on try ${number}` } },
            finishedAt: { state: 'value' as const, value: finishedAt },
            retryAt: { state: 'value' as const, value: retryAt },
            source: 'observation' as const,
        });

        provision.attempts = [failedTry(1, into(detail, 4.5), into(detail, 7.5)), failedTry(2, into(detail, 10.5), into(detail, 13.5)), unseen];

        const waitingToRetry = entryAt(runAt(detail, at(into(detail, 11.5))), provision.id)!;

        expect(waitingToRetry).toMatchObject({ status: 'pending', tries: 2, wakeAt: { state: 'value', value: into(detail, 13.5) }, error: { state: 'value', value: { firstLine: '503 on try 2' } } });
        expect(entryAt(runAt(detail, at(into(detail, 14.5))), provision.id)).toMatchObject({ tries: 3, wakeAt: { state: 'notYet' } });
    });

    it('counts the tries the observer saw start, and guesses no retry time it didn’t record', () => {
        // As the reader serves a completed run Spinto observed: each try's start and end, and no retry times.
        const detail = completedRun();
        const provision = entryAt(detail, 'step:provision workspace')!;
        const observed = (number: number, startedAt: string, finishedAt: string, outcome: 'failed' | 'succeeded') => ({
            number,
            outcome,
            error: outcome === 'failed' ? { state: 'value' as const, value: { message: `503 on try ${number}`, firstLine: `503 on try ${number}` } } : { state: 'none' as const },
            startedAt,
            finishedAt: { state: 'value' as const, value: finishedAt },
            retryAt: { state: 'unsupported' as const, reason: 'Spinto observes when a try ends, not when the runtime scheduled the next one' },
            source: 'observation' as const,
        });

        provision.attempts = [
            observed(1, provision.startedAt, into(detail, 4.5), 'failed'),
            observed(2, into(detail, 7.5), into(detail, 10.5), 'failed'),
            observed(3, into(detail, 13.5), valueOf(provision.finishedAt), 'succeeded'),
        ];

        const between = entryAt(runAt(detail, at(into(detail, 11.5))), provision.id)!;

        expect(between).toMatchObject({ status: 'pending', tries: 2, error: { state: 'value', value: { firstLine: '503 on try 2' } } });
        expect(between.wakeAt.state).not.toBe('value');
        expect(entryBar(between, into(detail, 11.5), at(into(detail, 11.5))).caption).toBe('Try 3 hasn’t started; when it’s due isn’t recorded');
        expect(entryAt(runAt(detail, at(into(detail, 5.5))), provision.id)).toMatchObject({ tries: 1 });
        expect(entryAt(runAt(detail, at(into(detail, 8.5))), provision.id)).toMatchObject({ tries: 2, wakeAt: { state: 'notYet' }, error: { state: 'notYet' } });
        expect(entryAt(runAt(detail, at(into(detail, 14.5))), provision.id)).toMatchObject({ tries: 3 });
    });

    it('calls a sleeping run waiting, as the live view does', () => {
        const detail = completedRun();
        const sleeping = runAt(detail, at(into(detail, 24.5)));

        expect(sleeping.run).toMatchObject({ status: 'waiting', activity: 'sleeping' });
        expect(sleeping.graph.frontier.kind).toBe('suspended');
    });
});
