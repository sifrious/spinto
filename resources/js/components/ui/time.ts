import { useSyncExternalStore } from 'react';

/*
 * One clock for every relative time on the page, so a table of fifty timestamps re-renders on one timer, not fifty.
 * It ticks every 10 seconds while the tab is visible, and once more when the tab comes back.
 */
const listeners = new Set<() => void>();
let now = Date.now();
let timer: ReturnType<typeof setInterval> | undefined;

const tick = () => {
    now = Date.now();
    listeners.forEach((listener) => listener());
};

const onVisibility = () => {
    if (document.visibilityState === 'visible') tick();
};

function subscribe(listener: () => void) {
    if (listeners.size === 0) {
        timer = setInterval(tick, 10_000);
        document.addEventListener('visibilitychange', onVisibility);
    }

    listeners.add(listener);

    return () => {
        listeners.delete(listener);

        if (listeners.size === 0) {
            clearInterval(timer);
            document.removeEventListener('visibilitychange', onVisibility);
        }
    };
}

/** The current time in milliseconds, updated every 10 seconds. */
export function useNow(): number {
    return useSyncExternalStore(
        subscribe,
        () => now,
        () => now,
    );
}

const relative = new Intl.RelativeTimeFormat('en', { numeric: 'auto' });

const steps: Array<[Intl.RelativeTimeFormatUnit, number]> = [
    ['second', 60],
    ['minute', 60],
    ['hour', 24],
    ['day', 30],
];

/** "3 minutes ago", "in 2 hours"; past 30 days, the date. */
export function formatRelative(at: number, reference: number): string {
    let amount = (at - reference) / 1000;

    if (Math.abs(amount) < 10) return amount <= 0 ? 'just now' : 'in a few seconds';

    for (const [unit, size] of steps) {
        if (Math.abs(amount) < size) return relative.format(Math.trunc(amount), unit);

        amount /= size;
    }

    return dateFormat.format(at);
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
export function formatUtc(at: number): string {
    return new Date(at).toISOString().replace('T', ' ').replace('Z', ' UTC');
}

/** The time in the browser's time zone, with the zone named. */
export function formatLocal(at: number): string {
    return localFormat.format(at);
}

/**
 * Milliseconds as Spinto writes durations: `850ms`, `1.2s`, `18.0s`, `2m 03s`, `3h 04m`, `3d 4h`. Two units at most,
 * and the second is padded so columns of durations line up.
 */
export function formatDuration(ms: number): string {
    const value = Math.max(0, ms);

    if (value < 1000) return `${Math.round(value)}ms`;

    const tenths = Math.round(value / 100) / 10;

    if (tenths < 60) return `${tenths.toFixed(1)}s`;

    const seconds = Math.round(value / 1000);

    if (seconds < 3600) return `${Math.floor(seconds / 60)}m ${pad(seconds % 60)}s`;

    const minutes = Math.round(value / 60_000);

    if (minutes < 1440) return `${Math.floor(minutes / 60)}h ${pad(minutes % 60)}m`;

    const hours = Math.round(value / 3_600_000);

    return `${Math.floor(hours / 24)}d ${hours % 24}h`;
}

const pad = (value: number) => String(value).padStart(2, '0');

/** An ISO 8601 duration for `<time datetime>`, such as `PT1.234S`. */
export function isoDuration(ms: number): string {
    return `PT${(Math.max(0, ms) / 1000).toFixed(3).replace(/\.?0+$/, '')}S`;
}
