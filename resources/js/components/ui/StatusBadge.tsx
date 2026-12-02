import { Badge } from '@fluxui-dev/react';
import type { Activity, RunStatus } from '../../contracts/spinto';
import { cn } from './cn';
import { iconFor, labelFor, toneColor, toneDot, toneFor, toneText, type Tone } from './tone';

export type StatusProps = {
    /** Any status word: a run or entry status, a wait state, an outcome. */
    status: string;
    /**
     * A run's activity. An unfinished run shows it in place of its stored status, because it says more: a `waiting`
     * run is sleeping, awaiting a resume, or waiting out a retry. The stored status is still read out to screen readers.
     */
    activity?: Activity | null | undefined;
    /** The text to show for a value the dashboard doesn't recognize, such as `statusRaw`. */
    raw?: string | undefined;
    className?: string;
};

export type StatusBadgeProps = StatusProps & { size?: 'sm' | 'base' };

// Activities that say more than the stored status they refine.
const refines: Partial<Record<RunStatus, Activity[]>> = {
    pending: ['queued'],
    waiting: ['sleeping', 'awaitingResume', 'retryScheduled', 'overdue', 'awaitingWorker'],
    running: ['running', 'leaseLapsed'],
};

/** The status a run or entry shows, its tone, and its word. */
export function describeStatus({ status, activity, raw }: StatusProps): { shown: string; tone: Tone; label: string } {
    const shown = activity && refines[status as RunStatus]?.includes(activity) ? activity : status;

    return { shown, tone: toneFor(shown), label: status === 'unrecognized' && raw ? raw : labelFor(shown) };
}

/** A status word in its tone, with a shape per status. The word is always shown; colour is never the only signal. */
export function StatusBadge({ size = 'sm', className, ...status }: StatusBadgeProps) {
    const { shown, tone, label } = describeStatus(status);

    return (
        <Badge
            size={size}
            color={toneColor[tone]}
            icon={iconFor(shown)}
            className={cn(tone === 'warning' && 'text-amber-800 dark:text-amber-200', className)}
            data-spinto-tone={tone}
            data-status={shown}
        >
            {label}
            <Refined shown={shown} status={status.status} />
        </Badge>
    );
}

/** A dot and the status word in its tone, for dense places such as graph nodes and timeline rows. */
export function StatusWord({ label, className, ...status }: StatusProps & { label?: string }) {
    const described = describeStatus(status);

    return (
        <span className={cn('inline-flex items-center gap-1.5', toneText[described.tone], className)} data-status={described.shown}>
            <span aria-hidden="true" className={cn('size-1.5 shrink-0 rounded-full', toneDot[described.tone])} />
            <span>
                {label ?? described.label}
                <Refined shown={described.shown} status={status.status} />
            </span>
        </span>
    );
}

function Refined({ shown, status }: { shown: string; status: string }) {
    return shown === status ? null : <span className="sr-only"> (status {labelFor(status).toLowerCase()})</span>;
}
