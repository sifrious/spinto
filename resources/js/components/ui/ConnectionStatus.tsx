import { Button, Tooltip } from '@fluxui-dev/react';
import { ArrowPathIcon } from '@fluxui-dev/react/icons';
import { useNow } from './clock';
import { cn } from './cn';
import { formatRelative } from './format';

/**
 * Whether what the page shows is current. `fresh`: the last read worked. `refreshing`: a read is taking a moment.
 * `stale`: the last read failed, so the page shows what it read before. `paused`: the tab is hidden. `final`: the run
 * has ended, so nothing on the page will change. `gone`: the run is no longer in the store. `refused`: the server
 * turned the read away, such as after the session ended.
 */
export type Connection = 'fresh' | 'refreshing' | 'stale' | 'paused' | 'final' | 'gone' | 'refused';

export type ConnectionStatusProps = {
    state: Connection;
    /** When the page last read the store successfully, in milliseconds. */
    updatedAt: number | null;
    /** How often the page re-reads the store. `0` means it doesn't. */
    intervalSeconds: number;
    /** Why the last refresh failed, as a sentence. */
    reason?: string | null;
    /** When a stale page tries again, in milliseconds, if it backs off instead of keeping to its interval. */
    retryAt?: number | null;
    /** Offered as "Retry now" while the page is stale. */
    onRetry?: () => void;
    className?: string;
};

const looks: Record<Connection, { dot: string; label: string; tone?: string }> = {
    fresh: { dot: 'bg-green-600 dark:bg-green-400', label: 'Live' },
    refreshing: { dot: 'bg-sky-500 dark:bg-sky-400', label: 'Refreshing…' },
    stale: { dot: 'bg-amber-500 dark:bg-amber-400', label: 'Stale', tone: 'text-tone-warning' },
    paused: { dot: 'bg-zinc-400 dark:bg-zinc-500', label: 'Paused' },
    final: { dot: 'bg-zinc-400 dark:bg-zinc-500', label: 'Final' },
    gone: { dot: 'bg-red-600 dark:bg-red-400', label: 'Gone from the store', tone: 'text-tone-danger' },
    refused: { dot: 'bg-red-600 dark:bg-red-400', label: 'Refresh refused', tone: 'text-tone-danger' },
};

/** Whether what the page shows is current, with why on hover, and a way to try again when it isn't. */
export function ConnectionStatus({ state, updatedAt, intervalSeconds, reason, retryAt, onRetry, className }: ConnectionStatusProps) {
    const now = useNow();
    const live = intervalSeconds > 0;
    const look = looks[state];
    const updated = updatedAt === null ? null : formatRelative(updatedAt, Math.max(now, updatedAt));
    const failure = reason ? ` ${reason}` : '';

    const explanations: Record<Connection, string> = {
        fresh: live ? `Spinto re-reads the workflow store every ${intervalSeconds} seconds while this tab is visible.` : 'This page shows the store as it was when the page loaded.',
        refreshing: `Spinto re-reads the workflow store every ${intervalSeconds} seconds while this tab is visible.`,
        stale: `The last refresh failed.${failure} ${retryAt ? `Spinto tries again ${retryAt > now ? formatRelative(retryAt, now) : 'now'}.` : `Spinto keeps trying every ${intervalSeconds} seconds.`}`,
        paused: 'Spinto stops re-reading the store while this tab is hidden, and reads it again when you come back.',
        final: 'The run has ended, so nothing on this page will change. Spinto no longer re-reads the store.',
        gone: 'This run is no longer in the store; workflow:prune may have removed it. The page shows what it last read.',
        refused: `The server refused the refresh.${failure} Reload the page to sign in again.`,
    };

    return (
        <span className={cn('inline-flex items-center gap-2', className)}>
            <Tooltip content={<span className="block max-w-64 font-normal">{explanations[state]}</span>}>
                <span className="inline-flex items-center gap-2 text-xs font-medium whitespace-nowrap text-zinc-500 dark:text-zinc-400" data-connection={state}>
                    <span aria-hidden="true" className={cn('size-1.5 rounded-full', look.dot)} />
                    {/* Only the state is live: the "updated" time changes every few seconds and would be read out each time. */}
                    <span role="status" className={look.tone}>
                        {state === 'fresh' && !live ? 'Snapshot' : look.label}
                    </span>
                    {updated && state !== 'refreshing' && <span className="text-zinc-500 dark:text-zinc-400">· updated {updated}</span>}
                </span>
            </Tooltip>
            {state === 'stale' && onRetry && (
                <Button size="xs" variant="ghost" icon={ArrowPathIcon} onClick={onRetry}>
                    Retry now
                </Button>
            )}
        </span>
    );
}
