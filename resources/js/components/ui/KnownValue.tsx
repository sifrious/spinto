import { Tooltip } from '@fluxui-dev/react';
import { ArchiveBoxXMarkIcon, EyeSlashIcon, NoSymbolIcon, QuestionMarkCircleIcon } from '@fluxui-dev/react/icons';
import type { ReactNode } from 'react';
import type { Known } from '../../contracts/spinto';
import { cn } from './cn';

type Absence = Exclude<Known<unknown>['state'], 'value'>;

const states = new Set(['value', 'none', 'notYet', 'unavailable', 'redacted', 'unsupported', 'unknown']);

/** Whether a value is a `Known<T>`, the contract's wrapper for values that may be absent. */
export function isKnown(value: unknown): value is Known<unknown> {
    return typeof value === 'object' && value !== null && 'state' in value && states.has((value as { state: unknown }).state as string);
}

/** The value of a `Known<T>`, or `null` for any absence. */
export function knownValue<T>(value: Known<T>): T | null {
    return value.state === 'value' ? value.value : null;
}

/** Words for one place, in place of the defaults, such as `{ none: 'no timeout' }`. */
export type KnownLabels = Partial<Record<Absence, string>>;

const quiet = 'text-zinc-500 dark:text-zinc-400';

/**
 * Every absence drawn and worded differently, so "the run hasn't got here yet", "the runtime never records this" and
 * "the policy hides this" never read the same:
 *
 * | state         | shows                         | means                                                   |
 * | ------------- | ----------------------------- | ------------------------------------------------------- |
 * | `none`        | —                             | the runtime recorded that there is nothing here          |
 * | `notYet`      | *not yet*                     | the run hasn't got this far                              |
 * | `unavailable` | ⊠ unavailable                 | recorded once, gone now (purged or pruned)               |
 * | `redacted`    | ◌ redacted, in a dashed box   | recorded, hidden by Spinto's payload policy              |
 * |               | left out, in a dashed box     | recorded, not included in this export (`LEFT_OUT`)       |
 * | `unsupported` | ⊘ not recorded by the runtime | this runtime or store never records it                  |
 * | `unknown`     | ? unknown                     | Spinto can't tell                                        |
 */
const absences: Record<Absence, { label: string; hint?: string; icon?: ReactNode; className: string }> = {
    none: { label: 'none', hint: 'Nothing recorded here.', className: quiet },
    notYet: { label: 'not yet', hint: "The run hasn't got this far yet.", className: cn(quiet, 'italic') },
    unavailable: { label: 'unavailable', icon: <ArchiveBoxXMarkIcon variant="micro" className="size-3.5" />, className: quiet },
    redacted: {
        label: 'redacted',
        icon: <EyeSlashIcon variant="micro" className="size-3.5" />,
        className: 'rounded border border-dashed border-zinc-300 px-1 text-zinc-600 dark:border-zinc-600 dark:text-zinc-300',
    },
    unsupported: { label: 'not recorded by the runtime', icon: <NoSymbolIcon variant="micro" className="size-3.5" />, className: quiet },
    unknown: { label: 'unknown', icon: <QuestionMarkCircleIcon variant="micro" className="size-3.5" />, className: 'text-tone-warning' },
};

export type KnownDescription = { state: 'value'; label: null; reason: null } | { state: Absence; label: string; reason: string | null };

/**
 * How an export words a payload it leaves out (`LEFT_OUT` in src/exports/mod.rs): withheld like a redacted value, but
 * not redacted, so it reads "left out".
 */
export const LEFT_OUT = 'Left out of this export';

/** What to say for a `Known` without a value: the absence in its own words, and the reason the runtime or the policy gave. */
export function describeKnown(known: Known<unknown>, labels: KnownLabels = {}): KnownDescription {
    if (known.state === 'value') return { state: 'value', label: null, reason: null };

    const reason = 'reason' in known ? known.reason : null;
    const leftOut = known.state === 'redacted' && reason?.startsWith(LEFT_OUT);

    return { state: known.state, label: labels[known.state] ?? (leftOut ? 'left out' : absences[known.state].label), reason };
}

export type KnownValueProps<T> = {
    value: Known<T>;
    /** Renders the value. Defaults to the value as text. */
    children?: (value: T) => ReactNode;
    labels?: KnownLabels;
    /**
     * Where an absence's reason goes: on hover (`tooltip`), which suits tables, or written out beside it (`inline`) or
     * under it (`below`), for detail views with room to read it. On hover, the four absences with a reason are
     * focusable, so keyboard users can read the reason too.
     */
    reason?: 'tooltip' | 'inline' | 'below';
    className?: string;
};

/** A value that may be absent, with every absence drawn differently and its reason given. */
export function KnownValue<T>({ value, children, labels, reason = 'tooltip', className }: KnownValueProps<T>) {
    if (value.state === 'value') return <>{children ? children(value.value) : String(value.value)}</>;

    const { label, reason: why } = describeKnown(value, labels);
    const { hint, className: look, ...absence } = absences[value.state];
    // A payload an export leaves out isn't hidden by the policy, so it doesn't carry the policy's icon.
    const icon = label === 'left out' ? undefined : absence.icon;
    const content = (
        <>
            {icon && (
                <span aria-hidden="true" className="shrink-0 self-center">
                    {icon}
                </span>
            )}
            {value.state === 'none' && !labels?.none ? (
                <>
                    <span aria-hidden="true">—</span>
                    <span className="sr-only">none</span>
                </>
            ) : (
                label
            )}
        </>
    );

    if (reason !== 'tooltip') {
        return (
            <span className={reason === 'inline' ? 'inline' : 'inline-flex flex-col items-start'} data-known={value.state}>
                <span className={cn('inline-flex items-center gap-1', look, className)}>{content}</span>
                {why && <span className={cn('text-xs', quiet, reason === 'inline' ? 'ms-1' : 'mt-0.5')}>{why}</span>}
            </span>
        );
    }

    return (
        <Tooltip content={why ?? hint}>
            {why ? (
                <button
                    type="button"
                    className={cn('inline-flex cursor-help items-center gap-1 text-start align-baseline underline decoration-dotted decoration-1 underline-offset-4', look, className)}
                    data-known={value.state}
                >
                    {content}
                </button>
            ) : (
                <span className={cn(look, className)} data-known={value.state}>
                    {content}
                </span>
            )}
        </Tooltip>
    );
}
