import { useSyncExternalStore } from 'react';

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
