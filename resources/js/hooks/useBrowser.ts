import { useEffect, useState, useSyncExternalStore } from 'react';

/** Whether a media query matches. Without `matchMedia`, such as in tests, it reports `fallback`. */
export function useMediaQuery(query: string, fallback = false): boolean {
    return useSyncExternalStore(
        (notify) => {
            if (typeof window === 'undefined' || !window.matchMedia) return () => {};

            const list = window.matchMedia(query);

            list.addEventListener('change', notify);

            return () => list.removeEventListener('change', notify);
        },
        () => (typeof window !== 'undefined' && window.matchMedia ? window.matchMedia(query).matches : fallback),
        () => fallback,
    );
}

export function usePrefersReducedMotion(): boolean {
    return useMediaQuery('(prefers-reduced-motion: reduce)', false);
}

/** The viewer's clock, ticking every `intervalMs` while `active`. */
export function useNow(intervalMs: number, active: boolean): number {
    const [now, setNow] = useState(() => Date.now());

    useEffect(() => {
        if (!active) return;

        setNow(Date.now());

        const timer = window.setInterval(() => setNow(Date.now()), intervalMs);

        return () => window.clearInterval(timer);
    }, [intervalMs, active]);

    return now;
}

/** Whether the tab is hidden, so live refresh can say it has paused. */
export function useDocumentHidden(): boolean {
    return useSyncExternalStore(
        (notify) => {
            if (typeof document === 'undefined') return () => {};

            document.addEventListener('visibilitychange', notify);

            return () => document.removeEventListener('visibilitychange', notify);
        },
        () => typeof document !== 'undefined' && document.hidden,
        () => false,
    );
}
