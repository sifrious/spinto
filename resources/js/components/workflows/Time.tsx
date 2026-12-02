import { formatClock, formatDateTime, formatUtc } from './format';

/**
 * A stored timestamp as `<time>`: the machine-readable UTC value in `datetime`, the full UTC time
 * in the title, and a local clock or date for reading.
 */
export function Time({ at, format = 'clock', className = '', field }: { at: string; format?: 'clock' | 'date'; className?: string; field?: string }) {
    const utc = formatUtc(at);

    return (
        <time dateTime={utc} title={field ? `${utc} UTC (${field})` : `${utc} UTC`} className={`tabular-nums ${className}`}>
            {format === 'clock' ? formatClock(at) : formatDateTime(at)}
        </time>
    );
}
