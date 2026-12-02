import type { ReloadOptions } from '@inertiajs/core';
import { router, usePoll } from '@inertiajs/react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { RunDetail } from '../contracts/spinto';
import { hasEnded } from '../components/workflows/status';
import { type Transitions, backoffDelay, contentKey, transitionsBetween } from './liveRun';
import { useDocumentHidden } from './useBrowser';

/**
 * Keeps an open run page current by re-reading the store.
 *
 * Polling is the transport: Inertia's `usePoll` sends a partial reload of the `detail` and `attempts` props while
 * the run is unfinished, and stops once it has ended. The server reads the store again on every
 * reload, so the page never patches state of its own; a reload after a failure replaces `detail`
 * whole, which is the reconciliation. Polls pause while the tab is hidden, back off after a
 * failure, and never overlap.
 *
 * Live props over broadcasting were considered as a faster path and left out. The runtime
 * dispatches only `RunCompleted`, `RunFailed` and `RunCancelled`, none of them broadcastable, so
 * the host would need a listener that rebroadcasts them, a broadcast connection (Reverb),
 * `reverb:start`, private-channel authorization that repeats Spinto's gate, and Echo in the
 * bundle. In return the page would learn only that a run ended, a few seconds sooner; steps,
 * retries, sleeps and waits still need polling. Polling alone stays the default and the only path.
 */

export type Connection =
    | { state: 'final' }
    | { state: 'live'; checkedAt: number | null }
    | { state: 'stale'; checkedAt: number | null; failures: number; retryAt: number; reason: string }
    | { state: 'gone'; checkedAt: number | null }
    | { state: 'refused'; checkedAt: number | null; status: number };

const NO_TRANSITIONS: Transitions = { entries: new Set(), run: false };

/** How long a real change stays highlighted. */
export const HIGHLIGHT_MS = 1600;

export interface LiveRun {
    /** The same object for as long as nothing the runtime recorded has changed. */
    detail: RunDetail | null;
    /** Entries that appeared or changed on the last refresh, while they are highlighted. */
    transitions: Transitions;
    connection: Connection;
    /** Whether polls are paused because the tab is hidden. */
    paused: boolean;
    /** Re-read the store now. */
    refresh: () => void;
}

export function useLiveRun(detail: RunDetail | null, intervalMs: number): LiveRun {
    const ended = detail === null || hasEnded(detail.run.status);
    const hidden = useDocumentHidden();

    // Dedupe: keep the previous object while the content key is the same, so memoized parts of the
    // page neither re-render nor re-animate on an unchanged refresh.
    const key = useMemo(() => (detail ? contentKey(detail) : ''), [detail]);
    const [applied, setApplied] = useState({ key, detail, transitions: NO_TRANSITIONS, version: 0 });

    if (applied.key !== key) {
        const transitions = applied.detail && detail ? transitionsBetween(applied.detail, detail) : NO_TRANSITIONS;

        setApplied({ key, detail, transitions, version: applied.version + 1 });
    }

    useEffect(() => {
        if (applied.transitions.entries.size === 0 && !applied.transitions.run) return;

        const timer = window.setTimeout(() => setApplied((current) => ({ ...current, transitions: NO_TRANSITIONS })), HIGHLIGHT_MS);

        return () => window.clearTimeout(timer);
    }, [applied.version, applied.transitions]);

    // Never 'final' itself: a run that has ended is final whatever the last refresh reported, and
    // Inertia calls onSuccess after it applies the read that ended the run.
    const [connection, setConnection] = useState<Exclude<Connection, { state: 'final' }>>({ state: 'live', checkedAt: null });
    const control = useRef({ inFlight: false, failures: 0, nextAt: 0, checkedAt: null as number | null });

    const fail = useCallback(
        (status: number | null) => {
            const state = control.current;

            if (status === 404) {
                setConnection({ state: 'gone', checkedAt: state.checkedAt });

                return;
            }

            if (status === 401 || status === 403 || status === 419) {
                setConnection({ state: 'refused', checkedAt: state.checkedAt, status });

                return;
            }

            state.failures += 1;
            state.nextAt = Date.now() + backoffDelay(state.failures, intervalMs);
            setConnection({
                state: 'stale',
                checkedAt: state.checkedAt,
                failures: state.failures,
                retryAt: state.nextAt,
                reason:
                    status === null
                        ? 'The server could not be reached.'
                        : status === 503
                          ? "The workflow store can't be read right now (503)."
                          : `The server answered ${status}.`,
            });
        },
        [intervalMs],
    );

    const options = useCallback(
        (): ReloadOptions => ({
            only: ['detail', 'attempts'],
            // Keep the address bar as the selection left it, even if a reload raced a click.
            preserveUrl: true,
            onBefore: () => {
                const state = control.current;

                if (state.inFlight || Date.now() < state.nextAt) return false;
            },
            onStart: () => {
                control.current.inFlight = true;
            },
            onSuccess: () => {
                const state = control.current;

                state.failures = 0;
                state.nextAt = 0;
                state.checkedAt = Date.now();
                setConnection({ state: 'live', checkedAt: state.checkedAt });
            },
            onHttpException: (response) => {
                fail(response.status);

                return false;
            },
            onNetworkError: () => {
                fail(null);

                return false;
            },
            onFinish: () => {
                control.current.inFlight = false;
            },
        }),
        [fail],
    );

    const { start, stop } = usePoll(intervalMs, options, { autoStart: false, background: 'pause' });
    const stopped = ended || connection.state === 'gone' || connection.state === 'refused';

    useEffect(() => {
        if (stopped) stop();
        else start();
    }, [stopped, start, stop]);

    const refresh = useCallback(() => {
        control.current.nextAt = 0;
        router.reload(options());
    }, [options]);

    // Coming back online is a good moment to reconcile, rather than waiting out the backoff.
    useEffect(() => {
        if (stopped) return;

        const online = () => refresh();

        window.addEventListener('online', online);

        return () => window.removeEventListener('online', online);
    }, [stopped, refresh]);

    return {
        detail: applied.detail,
        transitions: applied.transitions,
        connection: ended ? { state: 'final' } : connection,
        paused: hidden && !stopped,
        refresh,
    };
}
