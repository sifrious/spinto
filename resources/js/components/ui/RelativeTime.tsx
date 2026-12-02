import { Tooltip } from '@fluxui-dev/react';
import type { Timestamp } from '@/contracts/spinto';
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

/**
 * A time the runtime has planned, such as a sleep's end or a retry: "scheduled in 4 minutes". Once it has passed
 * without the store recording that it happened, it reads "scheduled, due 2 minutes ago": a scheduled time is never
 * written as if it had happened.
 */
export function ScheduledTime({ value, className }: { value: Timestamp; className?: string }) {
    const now = useNow();
    const at = Date.parse(value);

    if (Number.isNaN(at)) return <span className={className}>scheduled for {value}</span>;

    return (
        <Tooltip
            content={
                <span className="flex flex-col gap-0.5 font-normal">
                    <span>Scheduled for</span>
                    <span className="font-mono">{formatUtc(at)}</span>
                    <span className="text-zinc-300">{formatLocal(at)}</span>
                </span>
            }
        >
            <time dateTime={value} className={cn('whitespace-nowrap', className)} data-scheduled="">
                {at > now ? `scheduled ${formatRelative(at, now)}` : `scheduled, due ${formatRelative(at, now)}`}
            </time>
        </Tooltip>
    );
}
