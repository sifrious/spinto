import { Button } from '@fluxui-dev/react';
import { ArrowPathIcon } from '@fluxui-dev/react/icons';
import type { Connection } from '../../hooks/useLiveRun';
import { Time, formatRelative } from '../ui';

/**
 * Whether the page is current: refreshing, paused, stale after failed refreshes, or final because
 * the run ended. A stale page keeps showing what it last read, says so, and offers to retry.
 */
export function ConnectionStatus({ connection, paused, readAt, now, onRefresh }: { connection: Connection; paused: boolean; readAt: string; now: number; onRefresh: () => void }) {
    const checked = 'checkedAt' in connection && connection.checkedAt !== null ? new Date(connection.checkedAt).toISOString() : readAt;

    let dot = 'bg-zinc-400';
    let body;

    switch (connection.state) {
        case 'final':
            body = (
                <>
                    Final. Read at <Time value={readAt} format="clock" />
                </>
            );
            break;
        case 'live':
            dot = paused ? 'bg-zinc-400' : 'bg-sky-500';
            body = paused ? (
                <>Paused while this tab is hidden</>
            ) : (
                <>
                    Live. Read {formatRelative(checked, now)}
                </>
            );
            break;
        case 'stale':
            dot = 'bg-amber-500';
            body = (
                <>
                    Stale since <Time value={checked} format="clock" />. {connection.reason} Retrying {formatRelative(new Date(connection.retryAt).toISOString(), now).replace('just now', 'now')}.
                </>
            );
            break;
        case 'gone':
            dot = 'bg-red-500';
            body = <>This run is no longer in the store. It may have been pruned. Showing what was last read.</>;
            break;
        case 'refused':
            dot = 'bg-red-500';
            body = <>The server refused the refresh ({connection.status}). Reload the page to sign in again.</>;
            break;
    }

    return (
        <div className="flex flex-wrap items-center gap-2 text-xs text-zinc-600 dark:text-zinc-300" role="status" aria-live="polite" data-connection={connection.state}>
            <span aria-hidden="true" className={`size-2 shrink-0 rounded-full ${dot}`} />
            <span>{body}</span>
            {connection.state === 'stale' && (
                <Button size="xs" variant="ghost" icon={ArrowPathIcon} onClick={onRefresh}>
                    Retry now
                </Button>
            )}
        </div>
    );
}
