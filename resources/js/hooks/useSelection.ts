import { router } from '@inertiajs/react';
import { useCallback, useEffect, useState } from 'react';
import { entryUrl } from '../components/workflows/selection';

/**
 * The run page's one selection, kept in the URL as `?entry=`.
 *
 * Selecting is a client-side Inertia visit: `router.replace` with `preserveState` and
 * `preserveScroll` rewrites the current history entry's URL and its `selected` page prop without a
 * request. Inertia keeps the page object and the address bar in step, so a reload, a copied link
 * or a later partial reload all see the same selection, and no props are fetched again. Replacing
 * rather than pushing keeps the back button for leaving the page, not for undoing clicks.
 */
export function useSelection(initial: string | null) {
    const [selected, setSelected] = useState<string | null>(initial);

    // The server's selection wins when the page props change, such as on back and forward.
    useEffect(() => setSelected(initial), [initial]);

    const select = useCallback((id: string | null) => {
        setSelected(id);

        if (typeof window === 'undefined') return;

        router.replace({
            url: entryUrl(window.location.href, id),
            props: (props) => ({ ...props, selected: id, unknownEntry: null }),
            preserveState: true,
            preserveScroll: true,
        });
    }, []);

    return { selected, select };
}
