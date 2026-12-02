import type { AttemptTree, TreeStepTry, Workers } from '../../../contracts/observations';
import type { Known, Tone } from '../../../contracts/spinto';
import { formatDuration } from '../../ui/format';
import type { EvidenceClass } from '../core/evidence';
import type { NetworkEdge, NetworkInput, NetworkNode } from '../fields/networkLayout';
import type { TimelineInput, TimelineInterval, TimelineMarker } from '../fields/timelineLayout';

/*
 * Views of what Spinto's observer recorded (Observation and WorkerSighting rows): a run's job attempts, the advances
 * inside them and the step tries inside those; every try on a timeline; and workers over time.
 *
 * Ids come from position in the tree, not from entry ids and attempt numbers, because a try cut short by a killed
 * worker isn't counted: the try that reruns it reports the same attempt number. Observations are only appended, so a
 * mark keeps its id as more arrive.
 */

const value = <T>(known: Known<T>): T | undefined => (known.state === 'value' ? known.value : undefined);
const time = (known: Known<string>) => {
    const at = value(known);

    return at === undefined ? undefined : Date.parse(at);
};

const outcomeTone = (outcome: string | undefined): Tone | undefined => {
    switch (outcome) {
        case 'succeeded':
            return 'success';
        case 'failed':
        case 'failedFinal':
            return 'danger';
        case 'failedWillRetry':
        case 'interrupted':
        case 'retrying':
        case 'released':
            return 'warning';
        default:
            return undefined;
    }
};

const outcomeWord = (outcome: string | undefined) =>
    ({ succeeded: 'succeeded', failed: 'failed', failedWillRetry: 'failed, will retry', failedFinal: 'failed for good', interrupted: 'interrupted' })[outcome ?? ''] ?? outcome;

const known = <T>(known: Known<T>): EvidenceClass => (known.state === 'value' ? 'observed' : known.state === 'notYet' ? 'scheduled' : 'unknown');

const tryNote = (attempt: TreeStepTry) => {
    const outcome = value(attempt.outcome);
    const duration = value(attempt.durationMs);
    const parts = [`try ${attempt.attempt}`, attempt.outcome.state === 'notYet' ? 'running' : (outcomeWord(outcome) ?? 'outcome unknown')];

    if (duration !== undefined) parts.push(formatDuration(duration));

    return parts.join(' · ');
};

/** A run's job attempts, the advances inside them and the step tries inside those, as a tree read left to right. */
export function attemptNetwork(tree: AttemptTree): NetworkInput {
    const nodes: NetworkNode[] = [];
    const edges: NetworkEdge[] = [];
    let row = 0;

    tree.jobAttempts.forEach((jobAttempt, i) => {
        const job = value(jobAttempt.attempt);
        const tries = jobAttempt.advances.reduce((count, advance) => count + Math.max(1, advance.tries.length), 0);
        const height = Math.max(1, tries);
        const jobId = `job:${i}`;
        const outcome = job ? value(job.outcome) : undefined;
        const duration = job ? value(job.durationMs) : undefined;

        nodes.push({
            id: jobId,
            label: `Job attempt ${job?.attempt ?? '?'}`,
            note: [outcome ?? 'outcome unknown', duration === undefined ? undefined : formatDuration(duration)].filter(Boolean).join(' · '),
            tone: outcomeTone(outcome),
            evidence: job ? known(job.outcome) : 'unknown',
            at: [0, row + (height - 1) / 2],
        });

        let advanceRow = row;

        jobAttempt.advances.forEach((advance, j) => {
            const advanceId = `advance:${i}.${j}`;
            const span = Math.max(1, advance.tries.length);
            const advanceOutcome = value(advance.outcome);
            const advanceDuration = value(advance.durationMs);

            nodes.push({
                id: advanceId,
                label: 'Advance',
                note: [advanceOutcome ?? 'didn’t end', advanceDuration === undefined ? undefined : formatDuration(advanceDuration)].filter(Boolean).join(' · '),
                tone: outcomeTone(advanceOutcome),
                evidence: known(advance.outcome),
                at: [1, advanceRow + (span - 1) / 2],
            });
            edges.push({ from: jobId, to: advanceId, evidence: known(advance.outcome) });

            advance.tries.forEach((attempt, k) => {
                const tryId = `try:${i}.${j}.${k}`;

                nodes.push({ id: tryId, label: attempt.name, note: tryNote(attempt), tone: outcomeTone(value(attempt.outcome)), evidence: known(attempt.outcome), at: [2, advanceRow + k] });
                edges.push({ from: advanceId, to: tryId, evidence: known(attempt.outcome) });
            });

            advanceRow += span;
        });

        row += height;
    });

    return { nodes, edges };
}

/**
 * Every observed step try on one real time axis, one lane per entry. A try whose end wasn't observed, such as one cut
 * short when its worker was killed, gets a marker where it started instead of a bar that would claim when it ended.
 */
export function tryTimeline(tree: AttemptTree, width = 960): TimelineInput {
    const lanes = new Map<string, string>();
    const intervals: TimelineInterval[] = [];
    const markers: TimelineMarker[] = [];
    const now = Date.parse(tree.provenance.readAt);

    tree.jobAttempts.forEach((jobAttempt, i) =>
        jobAttempt.advances.forEach((advance, j) =>
            advance.tries.forEach((attempt, k) => {
                const id = `try:${i}.${j}.${k}`;
                const from = time(attempt.startedAt);
                const to = time(attempt.finishedAt);
                const outcome = value(attempt.outcome);

                if (!lanes.has(attempt.entryId)) lanes.set(attempt.entryId, attempt.name);
                if (from === undefined) return;

                if (to !== undefined || attempt.finishedAt.state === 'notYet') {
                    intervals.push({ id, lane: attempt.entryId, from, to: to ?? null, label: `try ${attempt.attempt}`, tone: outcomeTone(outcome), evidence: 'observed' });
                } else {
                    markers.push({ id, lane: attempt.entryId, at: from, label: `try ${attempt.attempt} ${outcomeWord(outcome) ?? 'ended'}, end not observed`, tone: outcomeTone(outcome) ?? 'warning', evidence: 'notRecorded' });
                }
            }),
        ),
    );

    return { lanes: [...lanes].map(([id, label]) => ({ id, label })), intervals, markers, now, width };
}

/**
 * Workers from when they started to when they last checked in. A worker still checking in has its next check-in
 * drawn as scheduled; one that missed it is marked not seen at the moment it was due.
 */
export function workerTimeline(workers: Workers, width = 960): TimelineInput {
    const now = Date.parse(workers.provenance.readAt);
    const intervals: TimelineInterval[] = [];
    const markers: TimelineMarker[] = [];
    const lanes = workers.workers.map((worker) => {
        const id = `worker:${worker.host}:${worker.pid}`;
        const lastSeen = Date.parse(worker.lastSeenAt);
        const due = Date.parse(worker.notSeenAfter);

        intervals.push({ id: `${id}:seen`, lane: id, from: Date.parse(worker.startedAt), to: lastSeen, label: worker.queues.join(', '), tone: 'neutral', evidence: 'observed' });

        if (worker.liveness === 'seen') intervals.push({ id: `${id}:due`, lane: id, from: lastSeen, to: due, label: 'next check-in due', evidence: 'scheduled' });
        else markers.push({ id: `${id}:notSeen`, lane: id, at: due, label: `pid ${worker.pid} not seen`, tone: 'danger', evidence: 'derived' });

        return { id, label: `${worker.host} · ${worker.pid}` };
    });

    return { lanes, intervals, markers, now, width };
}
