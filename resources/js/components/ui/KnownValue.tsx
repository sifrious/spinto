import { Tooltip } from '@fluxui-dev/react';
import { ArchiveBoxXMarkIcon, EyeSlashIcon, NoSymbolIcon, QuestionMarkCircleIcon } from '@fluxui-dev/react/icons';
import type { ReactNode } from 'react';
import type { Known } from '../../contracts/spinto';
import { cn } from './cn';

const states = new Set(['value', 'none', 'notYet', 'unavailable', 'redacted', 'unsupported', 'unknown']);

/** Whether a value is a `Known<T>`, the contract's wrapper for values that may be absent. */
export function isKnown(value: unknown): value is Known<unknown> {
    return typeof value === 'object' && value !== null && 'state' in value && states.has((value as { state: unknown }).state as string);
}

/** The value of a `Known<T>`, or `null` for any absence. */
export function knownValue<T>(value: Known<T>): T | null {
    return value.state === 'value' ? value.value : null;
}

export type KnownValueProps<T> = {
    value: Known<T>;
    /** Renders the value. Defaults to the value as text. */
    children?: (value: T) => ReactNode;
    className?: string;
};

const quiet = 'text-zinc-500 dark:text-zinc-400';

/**
 * A value that may be absent, with every absence drawn differently and explained on hover:
 *
 * | state         | shows                         | means                                                   |
 * | ------------- | ----------------------------- | ------------------------------------------------------- |
 * | `none`        | —                             | the runtime recorded that there is nothing here          |
 * | `notYet`      | *not yet*                     | the run hasn't got this far                              |
 * | `unavailable` | ⊠ unavailable                 | recorded once, gone now (purged or pruned)               |
 * | `redacted`    | ◌ redacted, in a dashed box   | recorded, hidden by Spinto's payload policy              |
 * | `unsupported` | ⊘ not recorded by the runtime | this runtime or store never records it                  |
 * | `unknown`     | ? unknown                     | Spinto can't tell                                        |
 *
 * The four absences with a reason are focusable, so keyboard users can read the reason too.
 */
export function KnownValue<T>({ value, children, className }: KnownValueProps<T>) {
    switch (value.state) {
        case 'value':
            return <>{children ? children(value.value) : String(value.value)}</>;

        case 'none':
            return (
                <Tooltip content="Nothing recorded here.">
                    <span className={cn(quiet, className)} data-known="none">
                        <span aria-hidden="true">—</span>
                        <span className="sr-only">none</span>
                    </span>
                </Tooltip>
            );

        case 'notYet':
            return (
                <Tooltip content="The run hasn't got this far yet.">
                    <span className={cn(quiet, 'italic', className)} data-known="notYet">
                        not yet
                    </span>
                </Tooltip>
            );

        case 'unavailable':
            return (
                <Reason reason={value.reason} state="unavailable" icon={<ArchiveBoxXMarkIcon variant="micro" className="size-3.5" />} className={cn(quiet, className)}>
                    unavailable
                </Reason>
            );

        case 'redacted':
            return (
                <Reason
                    reason={value.reason}
                    state="redacted"
                    icon={<EyeSlashIcon variant="micro" className="size-3.5" />}
                    className={cn('rounded border border-dashed border-zinc-300 px-1 text-zinc-600 dark:border-zinc-600 dark:text-zinc-300', className)}
                >
                    redacted
                </Reason>
            );

        case 'unsupported':
            return (
                <Reason reason={value.reason} state="unsupported" icon={<NoSymbolIcon variant="micro" className="size-3.5" />} className={cn(quiet, className)}>
                    not recorded by the runtime
                </Reason>
            );

        case 'unknown':
            return (
                <Reason reason={value.reason} state="unknown" icon={<QuestionMarkCircleIcon variant="micro" className="size-3.5" />} className={cn('text-tone-warning', className)}>
                    unknown
                </Reason>
            );
    }
}

function Reason({ reason, state, icon, className, children }: { reason: string; state: string; icon: ReactNode; className?: string; children: ReactNode }) {
    return (
        <Tooltip content={reason}>
            <button
                type="button"
                className={cn('inline-flex cursor-help items-center gap-1 text-start align-baseline underline decoration-dotted decoration-1 underline-offset-4', className)}
                data-known={state}
            >
                <span aria-hidden="true" className="shrink-0 self-center">
                    {icon}
                </span>
                {children}
            </button>
        </Tooltip>
    );
}
