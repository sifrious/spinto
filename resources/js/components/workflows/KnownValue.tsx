import type { ReactNode } from 'react';
import type { Known } from '../../contracts/spinto';
import { describeKnown } from './known';

type Labels = Partial<Record<Known<unknown>['state'], string>>;

const stateStyles: Record<Exclude<Known<unknown>['state'], 'value'>, string> = {
    none: 'text-zinc-500 dark:text-zinc-400',
    notYet: 'text-zinc-500 dark:text-zinc-400 italic',
    unavailable: 'text-zinc-500 dark:text-zinc-400',
    redacted: 'text-amber-700 dark:text-amber-300',
    unsupported: 'text-zinc-500 dark:text-zinc-400',
    unknown: 'text-zinc-500 dark:text-zinc-400',
};

/**
 * Renders a `Known` value, or says exactly which kind of absence it is, with the runtime's or the
 * policy's reason beneath when there is one.
 */
export function KnownValue<T>({
    known,
    children,
    labels,
    inlineReason = false,
}: {
    known: Known<T>;
    children: (value: T) => ReactNode;
    labels?: Labels;
    /** Show the reason on the same line, for tight rows; otherwise below. */
    inlineReason?: boolean;
}) {
    if (known.state === 'value') return <>{children(known.value)}</>;

    const description = describeKnown(known, labels);
    const style = stateStyles[known.state];

    return (
        <span className={inlineReason ? 'inline' : 'inline-flex flex-col'} data-known={known.state}>
            <span className={style}>{description.label}</span>
            {description.reason && (
                <span className={`text-xs text-zinc-500 dark:text-zinc-400 ${inlineReason ? 'ms-1' : 'mt-0.5'}`}>{description.reason}</span>
            )}
        </span>
    );
}
