import type { EntryKind, RunDetail, RunStatus, TimelineEvent } from '../../../contracts/spinto';
import type { Cue, Motion } from '../core/motion';

/**
 * A run as it stood at one moment, rebuilt from the timeline the run page already reads. Only recorded events move it:
 * the store keeps when each entry was reached and when it finished, not when each try ran, so a replay shows a step as
 * running from its first reach to its finish and says the tries in between weren't recorded.
 */

export type ReplayEntryState = 'notReached' | 'running' | 'sleeping' | 'waiting' | 'completed' | 'failed';

export interface ReplayFrame {
    at: number;
    run: RunStatus | 'notCreated';
    entries: Map<string, ReplayEntryState>;
    /** The last recorded event at or before `at`, if any. */
    last: TimelineEvent | null;
}

const time = (event: TimelineEvent) => Date.parse(event.at);

/** The recorded moments a replay steps between, oldest first, without duplicates. Scheduled times aren't included. */
export function replayMoments(detail: RunDetail): number[] {
    return [...new Set(detail.timeline.filter((event) => event.kind !== 'scheduled').map(time))].sort((a, b) => a - b);
}

export function replaySpan(detail: RunDetail): { start: number; end: number } {
    const moments = replayMoments(detail);

    return { start: moments[0] ?? Date.parse(detail.run.createdAt), end: moments[moments.length - 1] ?? Date.parse(detail.run.lastActivityAt) };
}

/** The run at `at` milliseconds since the epoch. */
export function frameAt(detail: RunDetail, at: number): ReplayFrame {
    const kinds = new Map<string, EntryKind>(detail.entries.map((entry) => [entry.id, entry.kind]));
    const entries = new Map<string, ReplayEntryState>(detail.entries.map((entry) => [entry.id, 'notReached']));
    let run: ReplayFrame['run'] = 'notCreated';
    let last: TimelineEvent | null = null;

    for (const event of [...detail.timeline].sort((a, b) => time(a) - time(b) || a.seq - b.seq)) {
        if (event.kind === 'scheduled' || time(event) > at) continue;

        last = event;
        const id = event.entryId;

        switch (event.kind) {
            case 'runCreated':
                run = 'pending';
                break;
            case 'entryReached':
                run = 'running';
                if (id) entries.set(id, kinds.get(id) === 'wait' ? 'waiting' : kinds.get(id) === 'sleep' ? 'sleeping' : 'running');
                if (id && kinds.get(id) === 'wait') run = 'waiting';
                break;
            case 'sleepScheduled':
                if (id) entries.set(id, 'sleeping');
                break;
            case 'retryScheduled':
                if (id) entries.set(id, 'running');
                break;
            case 'entryCompleted':
            case 'waitResumed':
                if (id) entries.set(id, 'completed');
                run = 'running';
                break;
            case 'waitTimedOut':
                if (id) entries.set(id, 'completed');
                break;
            case 'entryFailed':
                if (id) entries.set(id, 'failed');
                break;
            case 'runCompleted':
                run = 'completed';
                break;
            case 'runFailed':
                run = 'failed';
                break;
            case 'runCancelled':
                run = 'cancelled';
                break;
        }
    }

    return { at, run, entries, last };
}

/**
 * Cues that replay a run's recorded events at `speed` times real time, for a field drawing the run's graph: each entry
 * is revealed when it was reached and emphasised when it finished. Long quiet stretches are shown at their real length
 * divided by `speed`; nothing is skipped or invented.
 */
export function replayMotion(detail: RunDetail, speed = 1): Motion {
    const { start } = replaySpan(detail);
    const cues: Cue[] = [];
    const scale = (at: string) => (Date.parse(at) - start) / speed;

    for (const event of detail.timeline) {
        if (!event.entryId || event.kind === 'scheduled') continue;
        if (event.kind === 'entryReached') cues.push({ target: event.entryId, effect: 'reveal', at: scale(event.at), duration: 240 });
        if (event.kind === 'entryCompleted' || event.kind === 'waitResumed' || event.kind === 'entryFailed') cues.push({ target: event.entryId, effect: 'emphasise', at: scale(event.at), duration: 600 });
    }

    const length = Math.max(0, ...cues.map((cue) => cue.at + cue.duration));

    return { basis: 'observed', cues, length, speed };
}
