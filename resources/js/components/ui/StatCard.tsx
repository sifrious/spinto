import { Skeleton, Tooltip } from '@fluxui-dev/react';
import { Link } from '@inertiajs/react';
import { useId, type ReactNode } from 'react';
import type { Tone } from '../../contracts/spinto';
import { cn } from './cn';
import { toneDot } from './tone';

export type StatCardProps = {
    label: string;
    /** `null` when the number is unavailable; it shows as "—". */
    value: number | null;
    /** What exactly the number counts, such as "Unfinished runs whose pending entry is a sleep, right now." */
    counts: string;
    tone?: Tone;
    /** The list the number counts, filtered. */
    href?: string | null;
    className?: string;
};

const number = new Intl.NumberFormat('en');

/** One number on the overview, with the tone of what it counts and, on hover, exactly what it counts. */
export function StatCard({ label, value, counts, tone = 'neutral', href, className }: StatCardProps) {
    const description = useId();

    const body = (
        <>
            <span className="flex items-center gap-2 text-sm font-medium text-zinc-600 dark:text-zinc-300">
                <span aria-hidden="true" className={cn('size-2 shrink-0 rounded-full', toneDot[tone])} />
                {label}
            </span>
            <span className="block text-3xl font-semibold tracking-tight text-zinc-900 tabular-nums dark:text-white">
                {value === null ? (
                    <>
                        <span aria-hidden="true">—</span>
                        <span className="sr-only">unavailable</span>
                    </>
                ) : (
                    number.format(value)
                )}
            </span>
            <span id={description} className="sr-only">
                {counts}
            </span>
        </>
    );

    const classes = cn(
        'flex h-full flex-col justify-between gap-2 rounded-xl border border-zinc-200 bg-white px-4 py-3.5 dark:border-zinc-700 dark:bg-zinc-900',
        href && 'transition-colors hover:border-zinc-300 hover:bg-zinc-50 dark:hover:border-zinc-600 dark:hover:bg-zinc-800/60',
        className,
    );

    return (
        <Tooltip content={<span className="block max-w-64 font-normal">{counts}</span>}>
            {href ? (
                <Link href={href} className={classes} aria-describedby={description} data-stat={label}>
                    {body}
                </Link>
            ) : (
                <div className={classes} aria-describedby={description} data-stat={label}>
                    {body}
                </div>
            )}
        </Tooltip>
    );
}

/** The placeholder of a StatCard while its number loads. */
export function StatCardSkeleton({ label }: { label: ReactNode }) {
    return (
        <div className="rounded-xl border border-zinc-200 bg-white px-4 py-3.5 dark:border-zinc-700 dark:bg-zinc-900" aria-hidden="true">
            <span className="block text-sm font-medium text-zinc-400 dark:text-zinc-500">{label}</span>
            <Skeleton className="mt-3 h-7 w-16" />
        </div>
    );
}
