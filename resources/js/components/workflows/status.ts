import type { EntryKind, EntryStatus, ExecutionGraph, GraphNodeKind, RunStatus, RunSummary } from '../../contracts/spinto';

/*
 * The run page's own vocabulary: entry kinds, tries, and what an entry or run is doing. Tones and status words come
 * from the design system's one mapping, `toneFor` and `labelFor` in components/ui/tone.ts.
 */

const kindWords: Record<EntryKind | GraphNodeKind, string> = {
    step: 'step',
    sleep: 'sleep',
    wait: 'wait',
    inbox: 'inbox',
    unrecognized: 'entry',
    start: 'start',
    end: 'end',
    frontier: 'next',
};

/**
 * The graph node that stands for the earlier entries of a journal longer than Spinto reads. It is drawn as a frontier:
 * what lies there is unknown.
 */
export const UNREAD = 'run:unread';

/** Whether the run's journal is longer than Spinto read. */
export function isCut(detail: { graph: ExecutionGraph }): boolean {
    return detail.graph.nodes.some((node) => node.id === UNREAD);
}

/** An entry's kind in words. An unrecognized kind shows the raw value the store holds. */
export function kindLabel(kind: EntryKind | GraphNodeKind, raw?: string): string {
    return kind === 'unrecognized' && raw ? raw : kindWords[kind];
}

/** `1 try`, `3 tries`. */
export function formatTries(tries: number): string {
    return tries === 1 ? '1 try' : `${tries} tries`;
}

/** Whether the run has ended, so nothing about it will change again. */
export function hasEnded(status: RunStatus): boolean {
    return status === 'completed' || status === 'failed' || status === 'cancelled';
}

/**
 * The run's next scheduled wake, when it is waiting for one. While a worker is running the run, or
 * once it has ended, the stored `wake_at` is the previous schedule, so it isn't shown as the next.
 */
export function upcomingWake(run: Pick<RunSummary, 'wakeAt' | 'activity' | 'status'>): string | null {
    if (run.wakeAt.state !== 'value' || run.activity === 'running' || hasEnded(run.status)) return null;

    return run.wakeAt.value;
}

/**
 * What an entry is doing, as a status word for `toneFor` and `StatusWord`, from what the store recorded about it. A
 * pending step with an error is waiting out its backoff; a pending sleep or wait is suspended; a completed wait that
 * reached its timeout timed out.
 */
export function entryState(entry: { kind: EntryKind; status: EntryStatus; timedOut: boolean; error: { state: string } }): string {
    if (entry.status === 'pending') {
        if (entry.kind === 'step') return entry.error.state === 'value' ? 'retryScheduled' : 'pending';
        if (entry.kind === 'sleep') return 'sleeping';
        if (entry.kind === 'wait' || entry.kind === 'inbox') return 'waiting';
    }

    if (entry.status === 'completed' && entry.timedOut) return 'timedOut';

    return entry.status;
}
