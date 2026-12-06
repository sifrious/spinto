import {
    ArrowPathIcon,
    CheckCircleIcon,
    ClockIcon,
    ExclamationTriangleIcon,
    MinusCircleIcon,
    MoonIcon,
    NoSymbolIcon,
    PauseCircleIcon,
    PlayCircleIcon,
    QuestionMarkCircleIcon,
    XCircleIcon,
} from '../../kit/icons';
import type { BadgeColor, IconComponent } from '../../kit';
import type { Tone } from '../../contracts/spinto';

export type { Tone };

/**
 * The one mapping from a status word to its tone, for every vocabulary Spinto shows: run statuses, activities, entry
 * statuses, wait states, attempt outcomes and check outcomes. A word means the same thing wherever it appears, so
 * `failed` is danger on a run, a step and an attempt alike. Words it doesn't know are neutral.
 */
const tones: Record<string, Tone> = {
    // Run statuses and entry statuses.
    pending: 'neutral',
    running: 'info',
    waiting: 'info',
    completed: 'success',
    failed: 'danger',
    cancelled: 'neutral',
    unrecognized: 'neutral',

    // Activities.
    queued: 'neutral',
    sleeping: 'info',
    awaitingResume: 'info',
    retryScheduled: 'warning',
    overdue: 'warning',
    awaitingWorker: 'info',
    leaseLapsed: 'warning',
    finished: 'neutral',
    unknown: 'neutral',

    // Wait states.
    resumed: 'success',
    timedOut: 'warning',
    claimed: 'neutral',
    abandoned: 'neutral',

    // Attempt outcomes.
    succeeded: 'success',
    failedWillRetry: 'warning',
    failedFinal: 'danger',
    interrupted: 'warning',

    // Check outcomes.
    pass: 'success',
    fail: 'danger',
    blocked: 'warning',
    notRun: 'neutral',

    // Capabilities: what this deployment lets Spinto read. A missing capability is a fact, not a fault.
    supported: 'success',
    limited: 'info',
    unsupported: 'neutral',

    // How a queue driver counts its jobs.
    exact: 'success',
    approximate: 'info',
    notReported: 'neutral',

    // How far a run's records can be trusted.
    complete: 'success',
    partial: 'warning',
    unavailable: 'warning',
    none: 'neutral',
    atomic: 'success',
    interval: 'info',

    // What came of asking a queue driver.
    stale: 'warning',
    notAsked: 'neutral',

    // Batches and their members.
    inProgress: 'info',
    skipped: 'neutral',

    // Job attempts, as the observer records them.
    retrying: 'warning',
    released: 'neutral',

    // Worker processes, by their check-ins.
    seen: 'success',
    notSeen: 'warning',
};

export function toneFor(status: string | null | undefined): Tone {
    return (status && Object.hasOwn(tones, status) ? tones[status] : undefined) ?? 'neutral';
}

const labels: Record<string, string> = {
    awaitingResume: 'Awaiting resume',
    retryScheduled: 'Retry scheduled',
    overdue: 'Overdue',
    awaitingWorker: 'Resumed, waiting for a worker',
    leaseLapsed: 'Lease lapsed',
    timedOut: 'Timed out',
    failedWillRetry: 'Failed, will retry',
    failedFinal: 'Failed for good',
    interrupted: 'Interrupted: the worker stopped mid-try',
    notRun: 'Not run',
    pass: 'Passed',
    fail: 'Failed',
    unsupported: 'Not supported',
    notReported: 'Not reported by this driver',
    notAsked: 'No answer yet',
    inProgress: 'In progress',
    notSeen: 'Not seen',
};

/** The word shown for a status: `awaitingResume` reads "Awaiting resume". */
export function labelFor(status: string): string {
    if (Object.hasOwn(labels, status)) return labels[status]!;

    const words = status.replace(/([a-z])([A-Z])/g, '$1 $2').replace(/[_-]+/g, ' ').toLowerCase();

    return words.charAt(0).toUpperCase() + words.slice(1);
}

const icons: Record<string, IconComponent> = {
    pending: ClockIcon,
    queued: ClockIcon,
    running: PlayCircleIcon,
    waiting: PauseCircleIcon,
    awaitingResume: PauseCircleIcon,
    sleeping: MoonIcon,
    retryScheduled: ArrowPathIcon,
    overdue: ExclamationTriangleIcon,
    awaitingWorker: ClockIcon,
    leaseLapsed: ExclamationTriangleIcon,
    failedWillRetry: ArrowPathIcon,
    completed: CheckCircleIcon,
    succeeded: CheckCircleIcon,
    resumed: CheckCircleIcon,
    pass: CheckCircleIcon,
    failed: XCircleIcon,
    failedFinal: XCircleIcon,
    fail: XCircleIcon,
    cancelled: NoSymbolIcon,
    timedOut: ExclamationTriangleIcon,
    interrupted: ExclamationTriangleIcon,
    blocked: ExclamationTriangleIcon,
    notRun: MinusCircleIcon,
    claimed: MinusCircleIcon,
    abandoned: MinusCircleIcon,
    finished: MinusCircleIcon,
    supported: CheckCircleIcon,
    limited: MinusCircleIcon,
    unsupported: NoSymbolIcon,
    stale: ClockIcon,
    unavailable: ExclamationTriangleIcon,
    notAsked: MinusCircleIcon,
    inProgress: PlayCircleIcon,
    skipped: MinusCircleIcon,
    retrying: ArrowPathIcon,
    released: ArrowPathIcon,
    seen: CheckCircleIcon,
    notSeen: ExclamationTriangleIcon,
};

/** A shape for each status, so a badge differs by more than its colour. */
export function iconFor(status: string): IconComponent {
    return (Object.hasOwn(icons, status) ? icons[status] : undefined) ?? QuestionMarkCircleIcon;
}

/** The colour of each tone, for Badge and Callout. */
export const toneColor: Record<Tone, BadgeColor> = {
    neutral: 'zinc',
    info: 'sky',
    success: 'green',
    warning: 'amber',
    danger: 'red',
};

/** Text in a tone's colour, from the tokens in app.css. */
export const toneText: Record<Tone, string> = {
    neutral: 'text-tone-neutral',
    info: 'text-tone-info',
    success: 'text-tone-success',
    warning: 'text-tone-warning',
    danger: 'text-tone-danger',
};

/** A small filled mark in a tone's colour. */
export const toneDot: Record<Tone, string> = {
    neutral: 'bg-zinc-400 dark:bg-zinc-500',
    info: 'bg-sky-500 dark:bg-sky-400',
    success: 'bg-green-600 dark:bg-green-400',
    warning: 'bg-amber-500 dark:bg-amber-400',
    danger: 'bg-red-600 dark:bg-red-400',
};
