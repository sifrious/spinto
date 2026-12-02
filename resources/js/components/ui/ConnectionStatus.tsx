import { Tooltip } from '@fluxui-dev/react';
import { cn } from './cn';
import { formatRelative } from './format';
import { useNow } from './clock';

export type Connection = 'fresh' | 'refreshing' | 'stale';

export type ConnectionStatusProps = {
    state: Connection;
    /** When the page last read the store successfully, in milliseconds. */
    updatedAt: number | null;
    /** How often the page re-reads the store. `0` means it doesn't. */
    intervalSeconds: number;
    /** Why the last refresh failed, for a stale page. */
    reason?: string | null;
    className?: string;
};

const dots: Record<Connection, string> = {
    fresh: 'bg-green-600 dark:bg-green-400',
    refreshing: 'bg-sky-500 dark:bg-sky-400',
    stale: 'bg-amber-500 dark:bg-amber-400',
};

/** Whether what the page shows is current: live, refreshing, or stale because the last refresh failed. */
export function ConnectionStatus({ state, updatedAt, intervalSeconds, reason, className }: ConnectionStatusProps) {
    const now = useNow();
    const live = intervalSeconds > 0;
    const label = state === 'stale' ? 'Stale' : live ? 'Live' : 'Snapshot';
    const updated = updatedAt === null ? null : formatRelative(updatedAt, Math.max(now, updatedAt));

    const explanation =
        state === 'stale'
            ? `The last refresh failed${reason ? `: ${reason}` : ''}. Spinto keeps trying every ${intervalSeconds} seconds.`
            : live
              ? `Spinto re-reads the workflow store every ${intervalSeconds} seconds while this tab is visible.`
              : 'This page shows the store as it was when the page loaded.';

    return (
        <Tooltip content={<span className="block max-w-64 font-normal">{explanation}</span>}>
            <span
                className={cn('inline-flex items-center gap-2 text-xs font-medium whitespace-nowrap text-zinc-500 dark:text-zinc-400', className)}
                data-connection={state}
            >
                <span aria-hidden="true" className={cn('size-1.5 rounded-full', dots[state])} />
                {/* Only the state is live: the "updated" time changes every few seconds and would be read out each time. */}
                <span role="status" className={cn(state === 'stale' && 'text-tone-warning')}>
                    {state === 'refreshing' ? 'Refreshing…' : label}
                </span>
                {updated && state !== 'refreshing' && <span className="text-zinc-500 dark:text-zinc-400">· updated {updated}</span>}
            </span>
        </Tooltip>
    );
}
