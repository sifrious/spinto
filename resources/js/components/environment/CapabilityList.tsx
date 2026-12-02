import { Heading, Text } from '@fluxui-dev/react';
import { Fragment, type ReactNode } from 'react';
import { StatusBadge } from '../ui';
import type { CapabilityGroup, CapabilityRow } from './capabilities';

/** Text with `backticked` names set in code, as the capability descriptions write them. */
export function withCode(text: string): ReactNode {
    return text.split('`').map((part, index) =>
        index % 2 === 1 ? (
            <code key={index} className="rounded bg-zinc-100 px-1 py-px font-mono text-[0.8125rem] text-zinc-800 dark:bg-white/10 dark:text-zinc-100">
                {part}
            </code>
        ) : (
            <Fragment key={index}>{part}</Fragment>
        ),
    );
}

/**
 * What this deployment lets Spinto read, one group per part of the deployment and one row per capability: its name,
 * whether it is supported, what that means here, why not when it isn't, and where Spinto learned it. Any number of
 * groups and rows draw the same way, so a capability added to the contract needs no new layout.
 */
export function CapabilityList({ groups }: { groups: CapabilityGroup[] }) {
    return (
        <div className="space-y-10">
            {groups.map((group) => (
                <section key={group.key} aria-labelledby={`capabilities-${group.key}`} data-capability-group={group.key}>
                    <Heading id={`capabilities-${group.key}`} level={2} size="lg">
                        {group.title}
                    </Heading>
                    <Text className="mt-1 max-w-2xl">{withCode(group.description)}</Text>
                    <ul className="mt-4 divide-y divide-zinc-200 rounded-xl border border-zinc-200 bg-white px-4 sm:px-5 dark:divide-zinc-700 dark:border-zinc-700 dark:bg-zinc-900">
                        {group.rows.map((row) => (
                            <CapabilityItem key={row.key} row={row} />
                        ))}
                    </ul>
                </section>
            ))}
        </div>
    );
}

function CapabilityItem({ row }: { row: CapabilityRow }) {
    return (
        <li className="py-4" data-capability={row.key} data-status={row.status}>
            <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
                <h3 className="text-sm font-medium text-zinc-900 dark:text-white">{row.label}</h3>
                <StatusBadge status={row.status} className="shrink-0" />
            </div>
            <p className="mt-1.5 max-w-3xl text-sm text-zinc-600 dark:text-zinc-300">{withCode(row.detail)}</p>
            {row.reason && (
                <p className="mt-1.5 max-w-3xl text-sm text-zinc-600 dark:text-zinc-300" data-reason="">
                    <span className="font-medium text-zinc-900 dark:text-white">Why: </span>
                    {withCode(row.reason)}
                </p>
            )}
            {row.values.length > 0 && <Names names={row.values} label={`${row.label}: names`} />}
            {row.missing.length > 0 && <Names names={row.missing} label={`${row.label}: missing`} missing />}
            <p className="mt-2 text-xs text-zinc-500 dark:text-zinc-400">
                From <span className="font-mono">{row.source}</span>
            </p>
        </li>
    );
}

function Names({ names, label, missing = false }: { names: string[]; label: string; missing?: boolean }) {
    return (
        <div className="mt-2 flex flex-wrap items-baseline gap-1.5">
            {missing && <span className="text-xs font-medium text-tone-danger">Missing</span>}
            <ul className="flex flex-wrap gap-1.5" aria-label={label}>
                {names.map((name) => (
                    <li
                        key={name}
                        className={
                            missing
                                ? 'rounded bg-red-50 px-1.5 py-0.5 font-mono text-xs text-red-700 dark:bg-red-400/10 dark:text-red-300'
                                : 'rounded bg-zinc-100 px-1.5 py-0.5 font-mono text-xs text-zinc-700 dark:bg-white/10 dark:text-zinc-200'
                        }
                    >
                        {name}
                    </li>
                ))}
            </ul>
        </div>
    );
}
