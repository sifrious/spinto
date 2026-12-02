import { Badge } from '@fluxui-dev/react';
import type { ReactNode } from 'react';
import type { Known, Table } from '../../contracts/spinto';
import { EmptyState, KnownValue, Duration, Mono, StatusWord } from '../ui';
import { ResourceTable, TableSection } from '../admin';
import type { QueueDepth, SizeAccuracy } from './types';

const number = new Intl.NumberFormat('en');

/** A count as the driver reported it: exact, `≈` for an estimate, or "not reported" with the driver's reason. */
export function QueueCount({ count, accuracy }: { count: Known<number>; accuracy: Known<SizeAccuracy> }) {
    const approximate = accuracy.state === 'value' && accuracy.value === 'approximate';

    return (
        <KnownValue value={count} labels={{ unsupported: 'not reported' }}>
            {(value) => (
                <span className="tabular-nums" data-approximate={approximate ? '' : undefined}>
                    {approximate && (
                        <>
                            <span aria-hidden="true" className="me-0.5 text-zinc-500 dark:text-zinc-400">
                                ≈
                            </span>
                            <span className="sr-only">about </span>
                        </>
                    )}
                    {number.format(value)}
                </span>
            )}
        </KnownValue>
    );
}

/** How the driver counts: "Exact", "Approximate", or "Not reported by this driver" with why. */
export function SizeAccuracyWord({ accuracy }: { accuracy: Known<SizeAccuracy> }) {
    if (accuracy.state === 'value') return <StatusWord status={accuracy.value} />;

    return <KnownValue value={accuracy} labels={{ unsupported: 'Not reported by this driver', unavailable: 'Not reported by this driver' }} />;
}

/** How long the oldest pending job has waited, or that nothing is pending. */
export function OldestPending({ age }: { age: Known<number> }) {
    return (
        <KnownValue value={age} labels={{ none: 'nothing pending', unsupported: 'not reported' }}>
            {(ms) => <Duration ms={ms} />}
        </KnownValue>
    );
}

/** The queue's name, whether it is the default, and its connection and driver. */
export function QueueName({ depth }: { depth: QueueDepth }) {
    return (
        <span className="flex min-w-0 flex-col">
            <span className="flex items-center gap-2">
                <Mono className="truncate text-zinc-900 dark:text-white">{depth.queue}</Mono>
                {depth.isDefault && (
                    <Badge size="sm" color="zinc">
                        default
                    </Badge>
                )}
            </span>
            <span className="text-xs text-zinc-500 dark:text-zinc-400">
                {depth.connection} · {depth.driver} driver
            </span>
        </span>
    );
}

/** The cells a queue table draws itself, by column key. */
export const queueDepthCells: Partial<Record<string, (row: QueueDepth) => ReactNode>> = {
    queue: (row) => <QueueName depth={row} />,
    pending: (row) => <QueueCount count={row.pending} accuracy={row.accuracy} />,
    delayed: (row) => <QueueCount count={row.delayed} accuracy={row.accuracy} />,
    reserved: (row) => <QueueCount count={row.reserved} accuracy={row.accuracy} />,
    oldestPendingAgeMs: (row) => <OldestPending age={row.oldestPendingAgeMs} />,
    accuracy: (row) => <SizeAccuracyWord accuracy={row.accuracy} />,
};

/**
 * Each configured connection's queue with the driver's counts, read when the page loaded: pending, delayed, reserved
 * and the oldest pending job's age, each marked exact, approximate or not reported by this driver (SPEC R20).
 */
export function QueuesTable({ table, rows }: { table: Table; rows: QueueDepth[] }) {
    return (
        <div className="space-y-3">
            <TableSection label="Queues">
                {rows.length > 0 ? (
                    <ResourceTable table={table} rows={rows} caption="Queues, by connection" cells={queueDepthCells} />
                ) : (
                    <EmptyState heading={table.emptyState.heading} body={table.emptyState.body} />
                )}
            </TableSection>
            <p className="max-w-3xl text-xs text-zinc-500 dark:text-zinc-400">
                Pending counts jobs a worker can take now, including those whose reservation lapsed; delayed counts jobs waiting out a delay or a release; reserved
                counts jobs a worker holds. <span aria-hidden="true">≈</span> marks a count the driver estimates. A driver that keeps or counts no jobs reports
                nothing, which is never shown as zero.
            </p>
        </div>
    );
}
