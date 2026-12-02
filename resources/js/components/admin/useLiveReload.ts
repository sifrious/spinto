import { usePoll } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import type { Connection } from '@/components/ui';

export type LiveReload = {
    state: Connection;
    updatedAt: number | null;
    reason: string | null;
    intervalSeconds: number;
};

/**
 * Re-reads the store every `seconds` with an Inertia partial reload of the `only` props, while the tab is visible.
 * A failed reload leaves the page as it was and marks it stale instead of opening Inertia's error dialog; the next
 * reload that succeeds marks it fresh again. A reload shows as refreshing only when it takes longer than a moment, so
 * the status doesn't flicker every few seconds.
 */
export function useLiveReload(only: string[], seconds: number): LiveReload {
    const [state, setState] = useState<Connection>('fresh');
    const [updatedAt, setUpdatedAt] = useState<number | null>(() => Date.now());
    const [reason, setReason] = useState<string | null>(null);
    const slow = useRef<ReturnType<typeof setTimeout>>(undefined);
    const enabled = seconds > 0;

    useEffect(() => () => clearTimeout(slow.current), []);

    const stale = (why: string) => {
        clearTimeout(slow.current);
        setState('stale');
        setReason(why);
    };

    usePoll(
        Math.max(1, seconds) * 1000,
        {
            only,
            onStart: () => {
                clearTimeout(slow.current);
                slow.current = setTimeout(() => setState((current) => (current === 'stale' ? current : 'refreshing')), 800);
            },
            onSuccess: () => {
                clearTimeout(slow.current);
                setState('fresh');
                setReason(null);
                setUpdatedAt(Date.now());
            },
            onHttpException: (response) => {
                stale(`the server answered ${response.status}`);

                return false;
            },
            onNetworkError: () => {
                stale('the server could not be reached');

                return false;
            },
            onCancel: () => clearTimeout(slow.current),
        },
        { autoStart: enabled, background: 'pause' },
    );

    return { state, updatedAt, reason, intervalSeconds: enabled ? seconds : 0 };
}
