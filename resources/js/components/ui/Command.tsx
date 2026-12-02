import { CopyButton } from './Identifier';
import { cn } from './cn';

export type CommandProps = {
    /** The exact command, as the operator would type it. */
    command: string;
    /** The copy button's name, such as "Copy the retry command". */
    label?: string;
    className?: string;
};

/**
 * A command to run in a terminal, shown whole and monospaced, with a button that copies exactly the command. The
 * prompt sign is drawn, never copied. Spinto is read-only: where a dashboard would have a button, it shows this. It
 * doesn't print: a report records what happened, it isn't a runbook.
 */
export function Command({ command, label = 'Copy the command', className }: CommandProps) {
    return (
        <div
            className={cn(
                'flex min-w-0 items-start gap-1 rounded-lg border border-zinc-200 bg-zinc-50 py-1 ps-3 pe-1 print:hidden dark:border-zinc-700 dark:bg-zinc-800/60',
                className,
            )}
            data-command={command}
        >
            <code className="min-w-0 flex-1 py-1 font-mono text-[0.8125rem] leading-5 break-all whitespace-pre-wrap text-zinc-800 dark:text-zinc-100">
                <span aria-hidden="true" className="me-2 text-zinc-500 select-none dark:text-zinc-400">
                    $
                </span>
                <span className="select-all">{command}</span>
            </code>
            <CopyButton value={command} label={label} />
        </div>
    );
}
