import type { Activity, EntryKind, EntryStatus, GraphNodeKind, RunStatus, RunSummary, Tone } from '../../contracts/spinto';
import { formatRelative } from './format';

/**
 * The one mapping from a status to a tone. Every badge, node and bar on the run page colours
 * itself through this, and always shows the status word beside the colour.
 */
export function toneFor(status: RunStatus | EntryStatus | null | undefined, activity?: Activity): Tone {
    switch (status) {
        case 'completed':
            return 'success';
        case 'failed':
            return 'danger';
        case 'running':
            return 'info';
        case 'waiting':
            return activity === 'retryScheduled' ? 'warning' : 'info';
        case 'pending':
            return activity === 'retryScheduled' ? 'warning' : 'info';
        default:
            return 'neutral';
    }
}

export function toneForActivity(activity: Activity): Tone {
    switch (activity) {
        case 'running':
        case 'sleeping':
        case 'awaitingResume':
            return 'info';
        case 'retryScheduled':
            return 'warning';
        default:
            return 'neutral';
    }
}

/** Flux colour names for each tone. Info shares the dashboard's sky accent. */
export const toneColor = {
    neutral: 'zinc',
    info: 'sky',
    success: 'green',
    warning: 'amber',
    danger: 'red',
} as const satisfies Record<Tone, string>;

/** Text classes for a tone, for status words outside a badge. Each passes contrast in both themes. */
export const toneText: Record<Tone, string> = {
    neutral: 'text-zinc-600 dark:text-zinc-300',
    info: 'text-sky-700 dark:text-sky-300',
    success: 'text-green-700 dark:text-green-400',
    warning: 'text-amber-700 dark:text-amber-300',
    danger: 'text-red-700 dark:text-red-400',
};

/** Small solid dots that sit beside a status word. */
export const toneDot: Record<Tone, string> = {
    neutral: 'bg-zinc-400 dark:bg-zinc-500',
    info: 'bg-sky-500',
    success: 'bg-green-500',
    warning: 'bg-amber-500',
    danger: 'bg-red-500',
};

const statusWords: Record<RunStatus | EntryStatus, string> = {
    pending: 'pending',
    running: 'running',
    waiting: 'waiting',
    completed: 'completed',
    failed: 'failed',
    cancelled: 'cancelled',
    unrecognized: 'unrecognized',
};

/** The status word. An unrecognized status shows the raw value the store holds. */
export function statusLabel(status: RunStatus | EntryStatus, raw?: string): string {
    return status === 'unrecognized' && raw ? raw : statusWords[status];
}

const activityWords: Record<Activity, string> = {
    queued: 'queued',
    running: 'running',
    sleeping: 'sleeping',
    awaitingResume: 'awaiting resume',
    retryScheduled: 'retry scheduled',
    overdue: 'overdue',
    awaitingWorker: 'awaiting worker',
    leaseLapsed: 'lease lapsed',
    finished: 'finished',
    unknown: 'unknown',
};

export function activityLabel(activity: Activity): string {
    return activityWords[activity];
}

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

export function kindLabel(kind: EntryKind | GraphNodeKind, raw?: string): string {
    return kind === 'unrecognized' && raw ? raw : kindWords[kind];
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

/** A scheduled time relative to now: `in 4 s`, or `was due 2 s ago` once it has passed. */
export function scheduledPhrase(at: string, now: number): string {
    const relative = formatRelative(at, now);

    return relative.startsWith('in ') || relative === 'just now' ? relative : `was due ${relative}`;
}

/**
 * What an entry is doing, in words, from what the store recorded about it. A pending step with an
 * error is waiting out its backoff; a pending sleep or wait is suspended.
 */
export function entryStateLabel(entry: {
    kind: EntryKind;
    status: EntryStatus;
    statusRaw: string;
    timedOut: boolean;
    error: { state: string };
}): string {
    if (entry.status === 'pending') {
        if (entry.kind === 'step') return entry.error.state === 'value' ? 'retry scheduled' : 'pending';
        if (entry.kind === 'sleep') return 'sleeping';
        if (entry.kind === 'wait' || entry.kind === 'inbox') return 'waiting';
    }

    if (entry.status === 'completed' && entry.timedOut) return 'timed out';

    return statusLabel(entry.status, entry.statusRaw);
}

export function entryTone(entry: { kind: EntryKind; status: EntryStatus; timedOut: boolean; error: { state: string } }): Tone {
    if (entry.status === 'pending' && entry.kind === 'step' && entry.error.state === 'value') return 'warning';
    if (entry.status === 'completed' && entry.timedOut) return 'warning';

    return toneFor(entry.status);
}
