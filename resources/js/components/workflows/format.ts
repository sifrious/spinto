/**
 * Formatting for times, durations and sizes. Durations are exact to the millisecond the store
 * recorded; nothing here rounds a value into something the runtime didn't say.
 */

const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** `3 ms`, `18.0 s`, `1 m 4 s`, `2 h 5 m`, `7 d 0 h`. Negative durations read as zero. */
export function formatDuration(ms: number): string {
    const value = Math.max(0, ms);

    if (value < SECOND) return `${Math.round(value)} ms`;
    if (value < MINUTE) return `${(Math.floor(value / 100) / 10).toFixed(1)} s`;
    if (value < HOUR) return `${Math.floor(value / MINUTE)} m ${Math.floor((value % MINUTE) / SECOND)} s`;
    if (value < DAY) return `${Math.floor(value / HOUR)} h ${Math.floor((value % HOUR) / MINUTE)} m`;

    return `${Math.floor(value / DAY)} d ${Math.floor((value % DAY) / HOUR)} h`;
}

/** An offset from the run's start, such as `+3.017 s` or `+1 m 4 s`. */
export function formatOffset(ms: number): string {
    if (ms < 0) return `−${formatOffset(-ms).slice(1)}`;
    if (ms < MINUTE) return `+${(ms / SECOND).toFixed(3)} s`;

    return `+${formatDuration(ms)}`;
}

/** Milliseconds since the epoch, or `NaN` for a value that isn't a timestamp. */
export function toMillis(timestamp: string): number {
    return Date.parse(timestamp);
}

export function between(from: string, to: string): number {
    return toMillis(to) - toMillis(from);
}

type ZoneOptions = { timeZone?: string };

/** `03:23:35.724`, in the viewer's time zone unless one is given. */
export function formatClock(timestamp: string, { timeZone }: ZoneOptions = {}): string {
    const date = new Date(timestamp);

    if (Number.isNaN(date.getTime())) return timestamp;

    const parts = new Intl.DateTimeFormat('en-GB', {
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
        hourCycle: 'h23',
        timeZone,
    }).format(date);

    return `${parts}.${String(date.getUTCMilliseconds()).padStart(3, '0')}`;
}

/** `Dec 2, 2026, 03:23:32`, in the viewer's time zone unless one is given. */
export function formatDateTime(timestamp: string, { timeZone }: ZoneOptions = {}): string {
    const date = new Date(timestamp);

    if (Number.isNaN(date.getTime())) return timestamp;

    return new Intl.DateTimeFormat('en-US', {
        month: 'short',
        day: 'numeric',
        year: 'numeric',
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
        hourCycle: 'h23',
        timeZone,
    }).format(date);
}

/** The full UTC timestamp with milliseconds, for titles and `datetime` attributes. */
export function formatUtc(timestamp: string): string {
    const date = new Date(timestamp);

    return Number.isNaN(date.getTime()) ? timestamp : date.toISOString();
}

/** `4 s ago`, `in 6 d 23 h`, `just now`. */
export function formatRelative(timestamp: string, now: number): string {
    const delta = toMillis(timestamp) - now;

    if (Number.isNaN(delta)) return timestamp;
    if (Math.abs(delta) < SECOND) return 'just now';

    const amount = Math.abs(delta) < MINUTE ? `${Math.floor(Math.abs(delta) / SECOND)} s` : formatDuration(Math.abs(delta));

    return delta > 0 ? `in ${amount}` : `${amount} ago`;
}

/** `42 B`, `1.2 KB`, `3.4 MB`. */
export function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;

    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

/** `1 try`, `3 tries`. */
export function formatTries(tries: number): string {
    return tries === 1 ? '1 try' : `${tries} tries`;
}

/** Shortens a UUID to its last twelve characters for tight spaces; the full ID stays in the title. */
export function shortId(id: string): string {
    return id.length > 13 ? `…${id.slice(-12)}` : id;
}
