import { Badge } from '@fluxui-dev/react';
import type { Activity, RunStatus } from '../../contracts/spinto';
import { cn } from './cn';
import { iconFor, labelFor, toneColor, toneFor } from './tone';

export type StatusBadgeProps = {
    /** Any status word: a run or entry status, a wait state, an outcome. */
    status: string;
    /**
     * A run's activity. An unfinished run shows it in place of its stored status, because it says more: a `waiting`
     * run is sleeping, awaiting a resume, or waiting out a retry. The stored status is still read out to screen readers.
     */
    activity?: Activity | null;
    /** The text to show for a value the dashboard doesn't recognize, such as `statusRaw`. */
    raw?: string;
    size?: 'sm' | 'base';
    className?: string;
};

// Activities that say more than the stored status they refine.
const refines: Partial<Record<RunStatus, Activity[]>> = {
    pending: ['queued'],
    waiting: ['sleeping', 'awaitingResume', 'retryScheduled'],
    running: ['running'],
};

/** A status word in its tone, with a shape per status. The word is always shown; colour is never the only signal. */
export function StatusBadge({ status, activity, raw, size = 'sm', className }: StatusBadgeProps) {
    const shown = activity && refines[status as RunStatus]?.includes(activity) ? activity : status;
    const tone = toneFor(shown);
    const label = status === 'unrecognized' && raw ? raw : labelFor(shown);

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
            {shown !== status && <span className="sr-only"> (status {labelFor(status).toLowerCase()})</span>}
        </Badge>
    );
}
