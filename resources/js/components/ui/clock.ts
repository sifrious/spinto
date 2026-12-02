import { createContext, useContext, useSyncExternalStore } from 'react';

/**
 * How often relative times move on, in milliseconds: every 10 seconds unless a page asks for more. The run page asks for
 * every second while its run is unfinished, so its countdowns and elapsed times keep ticking:
 *
 *     <ClockInterval value={1000}>…</ClockInterval>
 */
export const ClockInterval = createContext(10_000);

type Clock = { now: number; subscribe: (listener: () => void) => () => void };

/*
 * One clock per interval for every relative time on the page, so a table of fifty timestamps re-renders on one timer,
 * not fifty. A clock ticks while the tab is visible, and once more when the tab comes back.
 */
const clocks = new Map<number, Clock>();

function clockFor(interval: number): Clock {
    const existing = clocks.get(interval);

    if (existing) return existing;

    const listeners = new Set<() => void>();
    let timer: ReturnType<typeof setInterval> | undefined;

    const tick = () => {
        clock.now = Date.now();
        listeners.forEach((listener) => listener());
    };

    const onVisibility = () => {
        if (document.visibilityState === 'visible') tick();
    };

    const clock: Clock = {
        now: Date.now(),
        subscribe(listener) {
            if (listeners.size === 0) {
                clock.now = Date.now();
                timer = setInterval(tick, interval);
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
        },
    };

    clocks.set(interval, clock);

    return clock;
}

/** The current time in milliseconds, updated as often as `ClockInterval` says: every 10 seconds by default. */
export function useNow(): number {
    const clock = clockFor(useContext(ClockInterval));

    return useSyncExternalStore(
        clock.subscribe,
        () => clock.now,
        () => clock.now,
    );
}
