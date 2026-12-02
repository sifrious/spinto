/*
 * How Spinto writes times, durations and sizes. Durations are exact to what the store recorded: nothing here rounds a
 * value up into something the runtime didn't say. Timestamps may be ISO 8601 text or milliseconds; text that isn't a
 * time comes back as it is.
 */

type At = number | string;

const millis = (at: At) => (typeof at === 'number' ? at : Date.parse(at));

/** The milliseconds from one timestamp to another. */
export function between(from: string, to: string): number {
    return Date.parse(to) - Date.parse(from);
}

const relative = new Intl.RelativeTimeFormat('en', { numeric: 'auto' });

const steps: Array<[Intl.RelativeTimeFormatUnit, number]> = [
    ['second', 60],
    ['minute', 60],
    ['hour', 24],
    ['day', 30],
];

/** "3 minutes ago", "in 2 hours"; past 30 days, the date. */
export function formatRelative(at: At, reference: number): string {
    const time = millis(at);

    if (Number.isNaN(time)) return String(at);

    let amount = (time - reference) / 1000;

    if (Math.abs(amount) < 10) return amount <= 0 ? 'just now' : 'in a few seconds';

    for (const [unit, size] of steps) {
        if (Math.abs(amount) < size) return relative.format(Math.trunc(amount), unit);

        amount /= size;
    }

    return dateFormat.format(time);
}

/** Whether a time the runtime planned has passed: the store hasn't recorded it yet, and a worker should have. */
export function isOverdue(at: At, now: number): boolean {
    return millis(at) <= now;
}

/**
 * A time the runtime has planned, such as a sleep's end or a retry: "in 4 minutes", or "was due 2 minutes ago" once it
 * has passed. A planned time is never written as if it happened. `future` and `past` go before it, such as "wakes" and
 * "wake was due".
 */
export function scheduledPhrase(at: At, now: number, future = '', past = 'was due'): string {
    return [isOverdue(at, now) ? past : future, formatRelative(at, now)].filter(Boolean).join(' ');
}

const dateFormat = new Intl.DateTimeFormat('en', { year: 'numeric', month: 'short', day: 'numeric' });

const localFormat = new Intl.DateTimeFormat('en', {
    weekday: 'short',
    year: 'numeric',
    month: 'short',
    day: 'numeric',
    hour: 'numeric',
    minute: '2-digit',
    second: '2-digit',
    timeZoneName: 'short',
});

/** `2026-12-02 03:22:02.736 UTC` */
export function formatUtc(at: At): string {
    const time = millis(at);

    return Number.isNaN(time) ? String(at) : new Date(time).toISOString().replace('T', ' ').replace('Z', ' UTC');
}

/** The time in the browser's time zone, with the zone named. */
export function formatLocal(at: At): string {
    const time = millis(at);

    return Number.isNaN(time) ? String(at) : localFormat.format(time);
}

type ZoneOptions = { timeZone?: string };

/** `03:23:35.724`, in the viewer's time zone unless one is given: for comparing times on one page. */
export function formatClock(at: At, { timeZone }: ZoneOptions = {}): string {
    const time = millis(at);

    if (Number.isNaN(time)) return String(at);

    const clock = new Intl.DateTimeFormat('en-GB', { hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle: 'h23', timeZone }).format(time);

    return `${clock}.${String(new Date(time).getUTCMilliseconds()).padStart(3, '0')}`;
}

/** `Dec 2, 2026, 03:23:35`, in the viewer's time zone unless one is given. */
export function formatDateTime(at: At, { timeZone }: ZoneOptions = {}): string {
    const time = millis(at);

    if (Number.isNaN(time)) return String(at);

    return new Intl.DateTimeFormat('en-US', {
        month: 'short',
        day: 'numeric',
        year: 'numeric',
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
        hourCycle: 'h23',
        timeZone,
    }).format(time);
}

/**
 * Milliseconds as Spinto writes durations: `850ms`, `1.2s`, `18.0s`, `2m 03s`, `3h 04m`, `3d 4h`. Two units at most,
 * the second padded so columns of durations line up, and never rounded up: 1,999 ms reads `1.9s`.
 */
export function formatDuration(ms: number): string {
    const value = Math.max(0, ms);

    if (value < 1000) return `${Math.floor(value)}ms`;
    if (value < 60_000) return `${(Math.floor(value / 100) / 10).toFixed(1)}s`;

    const seconds = Math.floor(value / 1000);

    if (seconds < 3600) return `${Math.floor(seconds / 60)}m ${pad(seconds % 60)}s`;

    const minutes = Math.floor(value / 60_000);

    if (minutes < 1440) return `${Math.floor(minutes / 60)}h ${pad(minutes % 60)}m`;

    const hours = Math.floor(value / 3_600_000);

    return `${Math.floor(hours / 24)}d ${hours % 24}h`;
}

const pad = (value: number) => String(value).padStart(2, '0');

/** An offset from a start, such as `+3.017s`, or `+1m 26s` past a minute. */
export function formatOffset(ms: number): string {
    if (ms < 0) return `−${formatOffset(-ms).slice(1)}`;

    return ms < 60_000 ? `+${(ms / 1000).toFixed(3)}s` : `+${formatDuration(ms)}`;
}

/** An ISO 8601 duration for `<time datetime>`, such as `PT1.234S`. */
export function isoDuration(ms: number): string {
    return `PT${(Math.max(0, ms) / 1000).toFixed(3).replace(/\.?0+$/, '')}S`;
}

/** `42 B`, `1.2 KB`, `3.4 MB`. */
export function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;

    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
