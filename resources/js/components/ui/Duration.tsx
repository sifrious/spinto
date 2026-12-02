import { cn } from './cn';
import { formatDuration, isoDuration } from './format';

export type DurationProps = {
    ms: number;
    /** `false` for an unfinished run's elapsed time, which grows: it reads "so far". */
    final?: boolean;
    /** A figure on its own, such as the overview's p95, in the size and face of the numbers beside it. */
    figure?: boolean;
    className?: string;
};

/** A length of time in Spinto's format: `1.2s`, `18.0s`, `2m 03s`, `3d 4h`. */
export function Duration({ ms, final = true, figure = false, className }: DurationProps) {
    return (
        <span className={cn('whitespace-nowrap', className)}>
            <time dateTime={isoDuration(ms)} className={figure ? 'tabular-nums' : 'font-mono text-[0.8125rem] tabular-nums'}>
                {formatDuration(ms)}
            </time>
            {!final && <span className="text-zinc-500 dark:text-zinc-400"> so far</span>}
        </span>
    );
}
