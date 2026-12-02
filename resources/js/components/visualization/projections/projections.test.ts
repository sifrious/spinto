import { describe, expect, it } from 'vitest';
import checksInterrupted from '../../../../../tests/fixtures/checks.interrupted.json';
import completed from '../../../../../tests/fixtures/run-detail.completed.json';
import failed from '../../../../../tests/fixtures/run-detail.failed.json';
import retrying from '../../../../../tests/fixtures/run-detail.retrying.json';
import waiting from '../../../../../tests/fixtures/run-detail.waiting.json';
import page from '../../../../../tests/fixtures/runs.page.json';
import type { RunDetail, RunSummary } from '../../../contracts/spinto';
import { failedRun, run } from '../../../test/fixtures';
import { validateMatrix } from '../fields/MatrixField';
import { checkMatrix } from './checkMatrix';
import { frameAt, replayMoments, replayMotion, replaySpan } from './replay';
import { failureClusters, statusClusters } from './runClusters';
import { runDiff } from './runDiff';
import { runNetwork } from './runNetwork';
import { runTimeline } from './runTimeline';
import { workflowShape } from './workflowShape';

// These are runs of the example application, serialized by the Rust contract types.
const done = completed as unknown as RunDetail;
const broken = failed as unknown as RunDetail;
const retry = retrying as unknown as RunDetail;
const paused = waiting as unknown as RunDetail;
const at = (iso: string) => Date.parse(iso);

describe('replay', () => {
    it('shows each entry as it stood at a recorded moment', () => {
        const frame = frameAt(done, at('2026-12-02T03:58:30Z'));

        expect(frame.run).toBe('running');
        expect(frame.entries.get('wait:customers.1.approval')).toBe('completed');
        expect(frame.entries.get('step:provision workspace')).toBe('running');
        expect(frame.entries.get('step:build welcome pack')).toBe('notReached');
    });

    it('shows a waiting run as waiting while its wait is open', () => {
        expect(frameAt(done, at('2026-12-02T03:58:26Z')).run).toBe('waiting');
    });

    it('ends where the store says the run ended', () => {
        const { end } = replaySpan(done);
        const frame = frameAt(done, end);

        expect(frame.run).toBe('completed');
        expect([...frame.entries.values()].every((state) => state === 'completed')).toBe(true);
    });

    it('is nothing before the run was created', () => {
        expect(frameAt(done, 0).run).toBe('notCreated');
    });

    it('steps between recorded moments only, never scheduled ones', () => {
        const moments = replayMoments(retry);

        expect(moments).not.toContain(at('2026-12-02T03:58:31.702483Z'));
        expect(moments).toEqual([...moments].sort((a, b) => a - b));
    });

    it('replays at a stated speed and says it is observed', () => {
        const motion = replayMotion(done, 4);

        expect(motion.basis).toBe('observed');
        expect(motion.speed).toBe(4);
        expect(motion.length).toBeCloseTo((replaySpan(done).end - replaySpan(done).start) / 4 + 600, -2);
    });
});

describe('run network', () => {
    it('draws entries the run hadn’t reached as ghosts', () => {
        const network = runNetwork(done, frameAt(done, at('2026-12-02T03:58:30Z')));
        const node = (id: string) => network.nodes.find((candidate) => candidate.id === id)!;

        expect(node('step:build welcome pack').ghost).toBe(true);
        expect(node('step:provision workspace').ghost).toBe(false);
        expect(node('run:end').ghost).toBe(true);
    });

    it('shows a step’s tries once it has finished', () => {
        expect(runNetwork(done).nodes.find((node) => node.id === 'step:provision workspace')!.badge).toBe('×3');
    });
});

describe('run timeline', () => {
    it('gives every entry a lane and draws the run’s end', () => {
        const timeline = runTimeline(done, at(done.run.lastActivityAt));

        expect(timeline.lanes).toHaveLength(done.entries.length);
        expect(timeline.markers!.some((marker) => marker.id.startsWith('run:'))).toBe(true);
        expect(timeline.intervals.every((interval) => interval.evidence === 'recorded')).toBe(true);
    });

    it('leaves an unfinished entry open', () => {
        const timeline = runTimeline(paused, at(paused.run.lastActivityAt));

        expect(timeline.intervals.find((interval) => interval.id === 'wait:customers.3.approval')!.to).toBeNull();
    });
});

describe('workflow shape', () => {
    it('joins the paths runs took and counts them', () => {
        const shape = workflowShape([done, broken, retry, paused]);
        const node = (id: string) => shape.nodes.find((candidate) => candidate.id === id)!;

        expect(shape.runs).toBe(4);
        expect(node('step:validate customer').note).toBe('4 of 4 runs, 1 failed');
        expect(node('step:validate customer').tone).toBe('danger');
        expect(shape.nodes.some((candidate) => candidate.id.startsWith('frontier'))).toBe(false);
        expect(shape.nodes.every((candidate) => candidate.evidence === 'derived')).toBe(true);
    });

    it('ends runs that ended differently at different nodes, each after the last entry it followed', () => {
        const shape = workflowShape([done, broken]);
        const into = (id: string) => shape.edges.filter((edge) => edge.to === id).map((edge) => edge.from);

        expect(into('run:end:failed')).toEqual(['step:validate customer']);
        expect(into('run:end:completed')).toEqual(['step:send welcome email']);
        expect(shape.nodes.some((node) => node.id === 'run:end')).toBe(false);
    });
});

describe('run diff', () => {
    it('matches entries by id and says which run reached each', () => {
        const diff = runDiff(broken, done);

        expect(diff.kinds.get('step:validate customer')).toBe('changed');
        expect(diff.kinds.get('step:send welcome email')).toBe('onlyAfter');
        expect(diff.nodes.find((node) => node.id === 'step:validate customer')!.note).toBe('failed ×3 → completed');
        expect(diff.kinds.get('run:end:failed')).toBe('onlyBefore');
        expect(diff.kinds.get('run:end:completed')).toBe('onlyAfter');
        expect(diff.kinds.get('run:start')).toBe('same');
    });
});

describe('clusters', () => {
    it('gathers runs by status, only for the statuses present', () => {
        const input = statusClusters((page as unknown as { items: RunSummary[] }).items);

        expect(input.clusters.map((cluster) => cluster.label)).toEqual(['Waiting', 'Completed', 'Failed', 'Cancelled']);
        expect(input.clusters.find((cluster) => cluster.label === 'Completed')!.members).toHaveLength(2);
    });

    it('draws only the newest runs past the limit and says how many there were', () => {
        const runs = Array.from({ length: 5 }, (_, index) => run({ id: `r${index}`, createdAt: new Date(Date.UTC(2026, 11, 1, 0, index)).toISOString() }));
        const cluster = statusClusters(runs, { limit: 3 }).clusters[0]!;

        expect(cluster.members.map((member) => member.id)).toEqual(['r2', 'r3', 'r4']);
        expect(cluster.note).toBe('3 newest of 5 runs');
    });

    it('groups failures by workflow, entry and first error line', () => {
        const other = { ...failedRun, id: 'x2' };
        const input = failureClusters([failedRun, other, run()]);

        expect(input.clusters).toHaveLength(1);
        expect(input.clusters[0]!.members).toHaveLength(2);
    });
});

describe('check matrix', () => {
    it('has a column per declared behavior and never fills a missing result with a pass', () => {
        const matrix = checkMatrix([checksInterrupted as unknown as RunDetail, done]);

        expect(validateMatrix(matrix)).toEqual([]);
        expect(matrix.columns.every((column) => column.id.startsWith('expectation:'))).toBe(true);
        expect(matrix.columns.length).toBeGreaterThan(0);
        expect(matrix.cells[done.run.id]).toEqual({});
    });
});
