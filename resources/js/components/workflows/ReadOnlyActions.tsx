import { Badge, Button } from '@fluxui-dev/react';
import { ArrowPathIcon, LockClosedIcon, StopCircleIcon } from '@fluxui-dev/react/icons';
import type { ComponentType } from 'react';
import type { RunStatus } from '../../contracts/spinto';
import { hasEnded } from './status';

/** The CLI command that does what a disabled button would, for its tooltip. */
export function cliCommand(action: 'retry' | 'cancel', runId: string): string {
    return `workflow:${action} ${runId}`;
}

/**
 * Retry and cancel, shown so people know where they would be, and disabled: Spinto never writes to
 * the workflow store. Each tooltip names the exact command that does it instead. The buttons stay
 * focusable (`aria-disabled`, not `disabled`) so keyboard users can read the tooltip too.
 */
export function ReadOnlyActions({ runId, status }: { runId: string; status: RunStatus }) {
    return (
        <div className="flex flex-wrap items-center gap-2" role="group" aria-label="Run actions, read-only">
            <Badge size="sm" icon={LockClosedIcon} iconVariant="micro">
                read-only
            </Badge>
            <ActionButton
                label="Retry"
                icon={ArrowPathIcon}
                command={cliCommand('retry', runId)}
                inapplicable={status === 'failed' ? null : "This run hasn't failed, so there is nothing to retry."}
            />
            <ActionButton
                label="Cancel"
                icon={StopCircleIcon}
                command={cliCommand('cancel', runId)}
                inapplicable={hasEnded(status) ? 'This run has ended, so there is nothing to cancel.' : null}
            />
        </div>
    );
}

function ActionButton({ label, icon, command, inapplicable }: { label: string; icon: ComponentType<{ className?: string }>; command: string; inapplicable: string | null }) {
    return (
        <Button
            size="sm"
            variant="outline"
            icon={icon}
            aria-disabled="true"
            data-cli={command}
            className="cursor-not-allowed opacity-50"
            onClick={(event) => event.preventDefault()}
            tooltip={
                <span className="block max-w-72">
                    Spinto is read-only. Run <code className="font-mono">{command}</code>
                    {inapplicable && <span className="mt-1 block font-normal text-zinc-300">{inapplicable}</span>}
                </span>
            }
        >
            {label}
        </Button>
    );
}
