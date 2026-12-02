import type { Tone } from '../../contracts/spinto';
import { type Span, placeSegment } from './durationScale';

export type SegmentVariant = 'work' | 'waiting' | 'scheduled' | 'gap';

export interface BarSegment {
    from: string;
    to: string;
    variant: SegmentVariant;
    tone: Tone;
    /** The interval is still going: it ends at the read time, not at a recorded finish. */
    open?: boolean;
    label: string;
}

const fills: Record<Tone, string> = {
    neutral: 'bg-zinc-400 dark:bg-zinc-500',
    info: 'bg-sky-500',
    success: 'bg-green-500/80 dark:bg-green-500/70',
    warning: 'bg-amber-500',
    danger: 'bg-red-500',
};

const outlines: Record<Tone, string> = {
    neutral: 'border-zinc-400 dark:border-zinc-500',
    info: 'border-sky-500',
    success: 'border-green-500',
    warning: 'border-amber-500',
    danger: 'border-red-500',
};

/**
 * Real durations on a bar that spans the run. Work is solid, waiting is light, scheduled time is a
 * dashed outline that never counts as having happened, and a stretch with no record is dotted.
 * The caption beside it carries the numbers; the bar only shows where the time went.
 */
export function DurationBar({ span, segments, className = '' }: { span: Span; segments: BarSegment[]; className?: string }) {
    return (
        <div aria-hidden="true" className={`relative h-1.5 w-full rounded-full bg-zinc-200/70 dark:bg-zinc-700/60 ${className}`}>
            {segments.map((segment, index) => {
                const placed = placeSegment(span, segment.from, segment.to);
                const style = { left: `${placed.left}%`, width: `${placed.width}%` };
                const variant =
                    segment.variant === 'work'
                        ? fills[segment.tone]
                        : segment.variant === 'waiting'
                          ? `${fills[segment.tone]} opacity-40`
                          : segment.variant === 'scheduled'
                            ? `border border-dashed bg-transparent ${outlines[segment.tone]}`
                            : 'border border-dotted border-zinc-400 bg-transparent dark:border-zinc-500';

                return (
                    <span
                        key={index}
                        title={segment.label}
                        data-segment={segment.variant}
                        className={`absolute inset-y-0 rounded-full ${variant} ${segment.open ? 'rounded-e-none' : ''} ${placed.overflows ? 'rounded-e-none border-e-0' : ''}`}
                        style={style}
                    />
                );
            })}
        </div>
    );
}
