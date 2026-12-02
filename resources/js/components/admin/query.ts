import { router } from '@inertiajs/react';

/** The query parameters that belong to the pagination, not to the filters, set to the newest page. */
export const newestPage = { cursor: null, trail: null, page: null };

/** The current page's URL, as an object, from Inertia's `page.url`. */
export function currentUrl(pageUrl: string): URL {
    const base = typeof window === 'undefined' ? 'http://localhost' : window.location.origin;

    return new URL(pageUrl, base);
}

/** The path and query of `url` with `changes` applied: a `null` or empty value removes the parameter. */
export function withQuery(pageUrl: string, changes: Record<string, string | null | undefined>): string {
    const url = currentUrl(pageUrl);

    for (const [key, value] of Object.entries(changes)) {
        if (value === null || value === undefined || value === '') url.searchParams.delete(key);
        else url.searchParams.set(key, value);
    }

    return `${url.pathname}${url.search}`;
}

/**
 * Visits the current page with new filters. Filtering starts over at the newest page, keeps the page's state (so the
 * search box keeps focus) and its scroll position, and writes the filters to the URL, so a filtered view can be
 * shared. Typing in the search box replaces the history entry instead of adding one per keystroke.
 */
export function applyFilters(pageUrl: string, changes: Record<string, string | null>, { replace = false } = {}) {
    const href = withQuery(pageUrl, { ...changes, ...newestPage });

    router.get(href, {}, { preserveState: true, preserveScroll: true, replace });
}
