import { describe, expect, it } from 'vitest';
import tree from '../../../tests/fixtures/observations.attempt-tree.json';
import page from '../../../tests/fixtures/observations.job-attempts.json';
import job from '../../../tests/fixtures/observations.job.json';
import throughput from '../../../tests/fixtures/observations.throughput.json';
import workers from '../../../tests/fixtures/observations.workers.json';
import type {
    AttemptTree,
    JobAttempt,
    JobHistory,
    JobNameThroughput,
    JobThroughput,
    RunJobLink,
    TreeAdvance,
    TreeJobAttempt,
    TreeStepTry,
    Worker,
    Workers,
} from './observations';

/*
 * The TypeScript mirror must name exactly the fields the Rust contracts serialize. Each key list is
 * checked by the compiler against its interface, and here against a record the reader wrote. `bounds` is absent unless a
 * limit cut the read, so recorded ones don't have it.
 */
type Keys<T> = Record<keyof T, true>;

const keys = <T>(list: Keys<T>) => Object.keys(list).sort();
const of = (value: object | undefined) => Object.keys(value ?? {}).sort();

const jobAttempt: Keys<JobAttempt> = {
    job: true,
    attempt: true,
    name: true,
    queue: true,
    outcome: true,
    finishedAt: true,
    durationMs: true,
    error: true,
    runs: true,
    trace: true,
    source: true,
};
const link: Keys<RunJobLink> = {
    runId: true,
    workflow: true,
    job: true,
    jobAttempt: true,
    advancedAt: true,
    advanceOutcome: true,
    jobOutcome: true,
    source: true,
};
const history: Keys<Omit<JobHistory, 'bounds'>> = { job: true, name: true, queue: true, attempts: true, failed: true, runs: true, provenance: true };
const attemptTree: Keys<AttemptTree> = { runId: true, jobAttempts: true, links: true, gaps: true, provenance: true };
const treeJobAttempt: Keys<TreeJobAttempt> = { attempt: true, advances: true };
const advance: Keys<TreeAdvance> = { workflow: true, outcome: true, startedAt: true, finishedAt: true, durationMs: true, tries: true };
const stepTry: Keys<TreeStepTry> = {
    entryId: true,
    name: true,
    attempt: true,
    outcome: true,
    startedAt: true,
    finishedAt: true,
    durationMs: true,
    error: true,
};
const workersKeys: Keys<Omit<Workers, 'bounds'>> = { checkInSeconds: true, workers: true, provenance: true };
const worker: Keys<Worker> = {
    host: true,
    pid: true,
    startedAt: true,
    connection: true,
    queues: true,
    lastSeenAt: true,
    liveness: true,
    notSeenAfter: true,
    source: true,
};
const throughputKeys: Keys<Omit<JobThroughput, 'bounds'>> = {
    range: true,
    since: true,
    until: true,
    attempts: true,
    perMinute: true,
    byOutcome: true,
    durations: true,
    jobs: true,
    aggregation: true,
};
const perName: Keys<JobNameThroughput> = { name: true, attempts: true, byOutcome: true, durations: true };

describe('the observations mirror', () => {
    it('names the fields of a recorded attempt tree', () => {
        expect(of(tree)).toEqual(keys(attemptTree));
        expect(of(tree.jobAttempts[0])).toEqual(keys(treeJobAttempt));
        expect(of(tree.jobAttempts[0]?.advances[0])).toEqual(keys(advance));
        expect(of(tree.jobAttempts[0]?.advances[0]?.tries[0])).toEqual(keys(stepTry));
        expect(of(tree.links[0])).toEqual(keys(link));
    });

    it('names the fields of a recorded job, its attempts and the workers', () => {
        expect(of(job)).toEqual(keys(history));
        expect(of(job.attempts[0])).toEqual(keys(jobAttempt));
        expect(of(page.items[0])).toEqual(keys(jobAttempt));
        expect(of(workers)).toEqual(keys(workersKeys));
        expect(of(workers.workers[0])).toEqual(keys(worker));
        expect(of(throughput)).toEqual(keys(throughputKeys));
        expect(of(throughput.jobs[0])).toEqual(keys(perName));
    });

    it('keeps the killed worker and the interrupted try', () => {
        const recorded = workers as unknown as Workers;
        const tries = (tree as unknown as AttemptTree).jobAttempts.flatMap((group) => group.advances.flatMap((advance) => advance.tries));

        expect(recorded.workers.map((entry) => entry.liveness)).toContain('notSeen');
        expect(tries.map((entry) => entry.outcome)).toContainEqual({ state: 'value', value: 'interrupted' });
    });
});
