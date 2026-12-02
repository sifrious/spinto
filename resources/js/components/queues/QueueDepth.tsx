import { Badge } from '../../kit';
import type { ReactNode } from 'react';
import type { Known, Table } from '../../contracts/spinto';
import { cn, EmptyState, KnownValue, Duration, Mono, sentence, StatusWord, Time, withCode } from '../ui';
import { ResourceTable, TableSection } from '../admin';
import type { QueueDepth, QueueProbe, SizeAccuracy } from './types';

const number = new Intl.NumberFormat('en');

const staleLook = 'text-zinc-500 italic dark:text-zinc-400';

/**
 * A count as the driver reported it: exact, `≈` for an estimate, or "not reported" with the driver's reason. A count
 * from an earlier answer is quieter and read out as the last one, and the queue's name says when it was.
 */
export function QueueCount({ count, accuracy, probe }: { count: Known<number>; accuracy: Known<SizeAccuracy>; probe?: QueueProbe | undefined }) {
    const approximate = accuracy.state === 'value' && accuracy.value === 'approximate';
    const stale = probe?.state === 'stale';

    return (
        <KnownValue value={count} labels={{ unsupported: 'not reported' }}>
            {(value) => (
                <span className={cn('tabular-nums', stale && staleLook)} data-approximate={approximate ? '' : undefined} data-stale={stale ? '' : undefined}>
                    {stale && <span className="sr-only">last known </span>}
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

/**
 * How the driver counts: "Exact", "Approximate", or "Not reported by this driver" with why. When the driver isn't
 * answering, that comes first: "Stale" or "Unavailable".
 */
export function SizeAccuracyWord({ accuracy, probe }: { accuracy: Known<SizeAccuracy>; probe?: QueueProbe | undefined }) {
    if (probe && unanswered.has(probe.state)) return <StatusWord status={probe.state} />;
    if (accuracy.state === 'value') return <StatusWord status={accuracy.value} />;

    return <KnownValue value={accuracy} labels={{ unsupported: 'Not reported by this driver', unavailable: 'Not reported by this driver' }} />;
}

const unanswered = new Set<QueueProbe['state']>(['stale', 'unavailable', 'notAsked']);

/** When the counts are from and why there are no newer ones, or why there are none. Nothing while the driver answers. */
export function ProbeNote({ probe }: { probe: QueueProbe | undefined }) {
    if (!probe || !unanswered.has(probe.state)) return null;

    return (
        <span className="mt-1 max-w-80 text-xs whitespace-normal text-tone-warning" data-probe={probe.state}>
            {probe.lastSuccessAt && (
                <>
                    Counts from <Time value={probe.lastSuccessAt} format="date" />.{' '}
                </>
            )}
            {probe.detail ? withCode(sentence(probe.detail)) : !probe.lastSuccessAt && 'Spinto hasn’t asked this driver yet.'}
        </span>
    );
}

/**
 * How long the oldest pending job had waited when the driver answered, or that nothing was pending. From an earlier
 * answer it looks and reads like the counts beside it.
 */
export function OldestPending({ age, probe }: { age: Known<number>; probe?: QueueProbe | undefined }) {
    const word = (
        <KnownValue value={age} labels={{ none: 'nothing pending', unsupported: 'not reported' }}>
            {(ms) => <Duration ms={ms} />}
        </KnownValue>
    );
    if (probe?.state !== 'stale' || (age.state !== 'value' && age.state !== 'none')) return word;

    return (
        <span className={staleLook} data-stale="">
            <span className="sr-only">last known </span>
            {word}
        </span>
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
            <ProbeNote probe={depth.probe} />
        </span>
    );
}

/** The cells a queue table draws itself, by column key. */
export const queueDepthCells: Partial<Record<string, (row: QueueDepth) => ReactNode>> = {
    queue: (row) => <QueueName depth={row} />,
    pending: (row) => <QueueCount count={row.pending} accuracy={row.accuracy} probe={row.probe} />,
    delayed: (row) => <QueueCount count={row.delayed} accuracy={row.accuracy} probe={row.probe} />,
    reserved: (row) => <QueueCount count={row.reserved} accuracy={row.accuracy} probe={row.probe} />,
    oldestPendingAgeMs: (row) => <OldestPending age={row.oldestPendingAgeMs} probe={row.probe} />,
    accuracy: (row) => <SizeAccuracyWord accuracy={row.accuracy} probe={row.probe} />,
};

/**
 * Each configured connection's queue with the driver's counts: pending, delayed, reserved and the oldest pending job's
 * age, each marked exact, approximate or not reported by this driver (SPEC R20). A driver that doesn't answer keeps its
 * last counts, marked stale, or has none, with why (R120).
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
                nothing, which is never shown as zero. Spinto asks every driver at once and waits two seconds at most; one that doesn’t answer is left alone for up to a
                minute, with its last counts marked stale.
            </p>
        </div>
    );
}
