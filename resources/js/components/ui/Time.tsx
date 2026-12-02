import { Tooltip } from '@fluxui-dev/react';
import type { Timestamp } from '../../contracts/spinto';
import { cn } from './cn';
import { formatClock, formatDateTime, formatLocal, formatRelative, formatUtc, isOverdue, scheduledPhrase } from './format';
import { useNow } from './clock';

export type TimeProps = {
    value: Timestamp;
    /**
     * `relative`, "3 minutes ago", stays current. `clock`, `03:23:35.724`, and `date`, `Dec 2, 2026, 03:23:35`, read in
     * the browser's time zone, for comparing the times on one page.
     */
    format?: 'relative' | 'clock' | 'date';
    /** The stored column the time comes from, such as `workflow_runs.created_at`, named on hover. */
    field?: string;
    className?: string;
};

/** A stored time in a `<time>` with the exact instant. Hovering shows the instant in UTC and in the browser's time zone. */
export function Time({ value, format = 'relative', field, className }: TimeProps) {
    const at = Date.parse(value);

    if (Number.isNaN(at)) return <span className={className}>{value}</span>;

    return (
        <Tooltip content={<Instant at={at} field={field} />}>
            <time dateTime={new Date(at).toISOString()} className={cn(format === 'relative' ? 'whitespace-nowrap' : 'tabular-nums', className)}>
                {format === 'relative' ? <Relative at={at} /> : format === 'clock' ? formatClock(at) : formatDateTime(at)}
            </time>
        </Tooltip>
    );
}

function Relative({ at }: { at: number }) {
    return formatRelative(at, useNow());
}

function Instant({ at, field, heading }: { at: number; field?: string | undefined; heading?: string }) {
    return (
        <span className="flex flex-col gap-0.5 font-normal">
            {heading && <span>{heading}</span>}
            <span className="font-mono">{formatUtc(at)}</span>
            <span className="text-zinc-300">{formatLocal(at)}</span>
            {field && <span className="font-mono text-zinc-300">{field}</span>}
        </span>
    );
}

export type ScheduledTimeProps = {
    value: Timestamp;
    /** What happens at the time, before it: "wakes", "next try", "times out". */
    future?: string;
    /** The same, once the time has passed: "wake was due", "next try was due". */
    past?: string;
    className?: string;
};

/**
 * A time the runtime has planned, such as a sleep's end or a retry: "wakes in 4 minutes", marked scheduled. Once it
 * has passed without the store recording that it happened, it reads "wake was due 2 minutes ago", marked overdue, the
 * runtime's own word for a run a worker should have picked up. A scheduled time is never written as if it happened.
 */
export function ScheduledTime({ value, future, past, className }: ScheduledTimeProps) {
    const now = useNow();
    const at = Date.parse(value);

    if (Number.isNaN(at)) return <span className={className}>{value}</span>;

    const overdue = isOverdue(at, now);

    return (
        <span className={cn('inline-flex flex-wrap items-baseline gap-x-1.5', className)}>
            <Tooltip content={<Instant at={at} heading={overdue ? 'Was scheduled for' : 'Scheduled for'} />}>
                <time dateTime={new Date(at).toISOString()} className="whitespace-nowrap" data-scheduled={overdue ? 'overdue' : 'scheduled'}>
                    {scheduledPhrase(at, now, future, past)}
                </time>
            </Tooltip>
            {overdue ? (
                <Tooltip
                    content={
                        <span className="block max-w-64 font-normal">
                            The store hasn’t recorded it yet. A running worker picks overdue runs up, and{' '}
                            <code className="font-mono">workflow:recover</code> wakes them.
                        </span>
                    }
                >
                    <button type="button" className="cursor-help rounded text-[0.6875rem] font-medium tracking-wide text-tone-warning uppercase">
                        overdue
                    </button>
                </Tooltip>
            ) : (
                <span className="text-[0.6875rem] font-medium tracking-wide text-zinc-500 uppercase dark:text-zinc-400">scheduled</span>
            )}
        </span>
    );
}
