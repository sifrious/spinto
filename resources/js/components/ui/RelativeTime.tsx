import { Tooltip } from '@fluxui-dev/react';
import type { Timestamp } from '../../contracts/spinto';
import { cn } from './cn';
import { formatLocal, formatRelative, formatUtc, useNow } from './time';

export type RelativeTimeProps = {
    value: Timestamp;
    /**
     * Shown before the relative time, such as `scheduled` for a time the runtime has planned but not reached. A
     * scheduled time is never written as if it had happened.
     */
    prefix?: string;
    className?: string;
};

/**
 * "3 minutes ago" that stays current, in a `<time>` with the exact instant. Hovering shows the instant in UTC and in
 * the browser's time zone.
 */
export function RelativeTime({ value, prefix, className }: RelativeTimeProps) {
    const now = useNow();
    const at = Date.parse(value);

    if (Number.isNaN(at)) return <span className={className}>{value}</span>;

    return (
        <Tooltip
            content={
                <span className="flex flex-col gap-0.5 font-normal">
                    <span className="font-mono">{formatUtc(at)}</span>
                    <span className="text-zinc-300">{formatLocal(at)}</span>
                </span>
            }
        >
            <time dateTime={value} className={cn('whitespace-nowrap', className)}>
                {prefix && <span className="text-zinc-500 dark:text-zinc-400">{prefix} </span>}
                {formatRelative(at, now)}
            </time>
        </Tooltip>
    );
}

export type ScheduledTimeProps = {
    value: Timestamp;
    /** What happens at the time, before it: "wakes", "next try", "times out". */
    future: string;
    /** The same, once the time has passed: "wake was due", "next try was due". */
    past: string;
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

    if (Number.isNaN(at)) return <span className={className}>{future} at {value}</span>;

    const overdue = at <= now;

    return (
        <span className={cn('inline-flex flex-wrap items-baseline gap-x-1.5', className)}>
            <Tooltip
                content={
                    <span className="flex flex-col gap-0.5 font-normal">
                        <span>{overdue ? 'Was scheduled for' : 'Scheduled for'}</span>
                        <span className="font-mono">{formatUtc(at)}</span>
                        <span className="text-zinc-300">{formatLocal(at)}</span>
                    </span>
                }
            >
                <time dateTime={value} className="whitespace-nowrap" data-scheduled={overdue ? 'overdue' : 'scheduled'}>
                    {overdue ? past : future} {formatRelative(at, now)}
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
