import { LockClosedIcon } from '@fluxui-dev/react/icons';
import type { Action } from '../../contracts/spinto';
import { Command, cn } from '../ui';

/**
 * A record's actions, Filament-style, for a read-only release: each action's name, the exact command that does it with
 * a copy button, and why the dashboard doesn't run it. An action without a command says so instead of offering
 * nothing.
 */
export function ActionCommands({ actions, className }: { actions: Action[]; className?: string }) {
    if (actions.length === 0) return null;

    return (
        <ul className={cn('space-y-4', className)} aria-label="Actions, as commands" data-actions="">
            {actions.map((action) => (
                <li key={action.key} className="space-y-1.5" data-action={action.key}>
                    <div className="flex items-baseline justify-between gap-3 text-sm">
                        <span className="font-medium text-zinc-900 dark:text-white">{action.label}</span>
                        {!action.enabled && (
                            <span className="inline-flex shrink-0 items-center gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                <LockClosedIcon variant="micro" className="size-3" aria-hidden="true" />
                                run it yourself
                            </span>
                        )}
                    </div>
                    {action.cliEquivalent ? (
                        <Command command={action.cliEquivalent} label={`Copy the ${action.label.toLowerCase()} command`} />
                    ) : (
                        <p className="text-sm text-zinc-500 dark:text-zinc-400">No command does this.</p>
                    )}
                    {action.disabledReason && <p className="text-xs text-zinc-500 dark:text-zinc-400">{action.disabledReason}</p>}
                </li>
            ))}
        </ul>
    );
}
