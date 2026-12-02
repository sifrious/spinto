import { Callout } from '@fluxui-dev/react';
import { ExclamationTriangleIcon } from '@fluxui-dev/react/icons';
import { Link } from '@inertiajs/react';
import { useMemo } from 'react';
import { ErrorLine, TableSection } from '../admin';
import { Duration, EmptyState, StatusWord, cn, formatClock, formatDuration, toneFor } from '../ui';
import { DurationBar } from '../visualization/DurationBar';
import type { Span } from '../visualization/durationScale';
import { TraceLinkView, TracingNotConfigured } from './TraceLink';
import type { AttemptTree } from './types';
import { hasTraces, waterfall, type WaterfallRow } from './waterfall';

export type AttemptWaterfallProps = {
    tree: AttemptTree;
    /** When the tree was read: an unfinished advance or try runs to here. */
    readAt: string;
    /** The entry the run page has selected, shared with its graph, timeline and inspector. */
    selected?: string | null;
    /** Select a step try's entry, as a click on its graph node does. */
    onSelect?: (entryId: string) => void;
    /** A job's history page, for a job attempt's name (SPEC R25). */
    jobHref?: (job: string) => string;
};

type RowLinks = Pick<AttemptWaterfallProps, 'selected' | 'onSelect' | 'jobHref'>;

// Static, so Tailwind sees every class.
const indent = ['ps-0', 'ps-5', 'ps-10'] as const;

/**
 * A run's attempt tree as a waterfall: each job attempt, the advances it ran and the step tries inside those, nested
 * in that order, on one time axis, with their outcomes, durations, failures and trace links (SPEC R32). Bars only show
 * where the time went; every number is written beside them. The nesting is real list nesting, so it reads in order
 * without the bars.
 */
export function AttemptWaterfall({ tree, readAt, selected = null, onSelect, jobHref }: AttemptWaterfallProps) {
    const links: RowLinks = { selected, onSelect, jobHref };
    const { span, rows } = useMemo(() => waterfall(tree, readAt), [tree, readAt]);
    const groups = useMemo(() => nest(rows), [rows]);

    return (
        <div className="@container space-y-4" data-waterfall="">
            {!hasTraces(tree) && <TracingNotConfigured />}

            {tree.gaps.length > 0 && (
                <Callout variant="warning" icon={ExclamationTriangleIcon} heading="Gaps in what Spinto observed" data-gaps="">
                    <ul className="mt-1 list-disc space-y-1 ps-5 text-sm">
                        {tree.gaps.map((gap) => (
                            <li key={gap}>{gap}</li>
                        ))}
                    </ul>
                </Callout>
            )}

            <TableSection label="Attempt tree">
                {rows.length === 0 ? (
                    <EmptyState
                        heading="No job attempts observed for this run"
                        body="Spinto records job attempts once it is installed, in workers that run it. This run’s attempts ran before then, or on a worker without Spinto."
                    />
                ) : (
                    <div className="py-2">
                        {span && <Axis span={span} />}
                        <ol aria-label="Job attempts, with the advances and step tries inside them" className="divide-y divide-zinc-100 dark:divide-white/5">
                            {groups.map((job) => (
                                <li key={job.row.key}>
                                    <Row row={job.row} span={span} {...links} />
                                    {job.advances.length > 0 && (
                                        <ol aria-label={`Advances in ${job.row.subtitle}`}>
                                            {job.advances.map((advance) => (
                                                <li key={advance.row.key}>
                                                    <Row row={advance.row} span={span} {...links} />
                                                    {advance.tries.length > 0 && (
                                                        <ol aria-label="Step tries in this advance">
                                                            {advance.tries.map((attempt) => (
                                                                <li key={attempt.key}>
                                                                    <Row row={attempt} span={span} {...links} />
                                                                </li>
                                                            ))}
                                                        </ol>
                                                    )}
                                                </li>
                                            ))}
                                        </ol>
                                    )}
                                </li>
                            ))}
                        </ol>
                    </div>
                )}
            </TableSection>
        </div>
    );
}

type Nested = { row: WaterfallRow; advances: Array<{ row: WaterfallRow; tries: WaterfallRow[] }> };

/** The flat rows back into job attempts, their advances, and the tries inside those. */
function nest(rows: WaterfallRow[]): Nested[] {
    const jobs: Nested[] = [];

    for (const row of rows) {
        if (row.depth === 0) jobs.push({ row, advances: [] });
        else if (row.depth === 1) jobs.at(-1)?.advances.push({ row, tries: [] });
        else jobs.at(-1)?.advances.at(-1)?.tries.push(row);
    }

    return jobs;
}

// By the waterfall's own width, not the window's: beside the run page's inspector it gets far less than the window.
const grid = 'grid grid-cols-[minmax(0,1fr)_5rem] gap-x-4 @2xl:grid-cols-[minmax(0,15rem)_minmax(0,1fr)_5rem] @4xl:grid-cols-[minmax(0,18rem)_minmax(0,1fr)_5rem]';

/** Where the time axis starts, and how long it spans. */
function Axis({ span }: { span: Span }) {
    return (
        <div className={cn(grid, 'pb-2 text-xs text-zinc-500 @max-2xl:hidden dark:text-zinc-400')} aria-hidden="true">
            <span>Job attempt › advance › step try</span>
            <span className="flex justify-between font-mono tabular-nums">
                <span>{formatClock(Date.parse(span.start))}</span>
                <span>+{formatDuration(Date.parse(span.end) - Date.parse(span.start))}</span>
            </span>
            <span className="text-end">Duration</span>
        </div>
    );
}

function Row({ row, span, selected, onSelect, jobHref }: { row: WaterfallRow; span: Span | null } & RowLinks) {
    const href = row.job && jobHref ? jobHref(row.job) : null;
    const isSelected = row.entryId !== null && row.entryId === selected;
    const title = <span className={cn('truncate font-mono text-[0.8125rem]', row.depth === 0 ? 'font-medium text-zinc-900 dark:text-white' : 'text-zinc-800 dark:text-zinc-100')}>{row.title}</span>;

    return (
        <div
            className={cn(grid, 'items-center gap-y-1.5 py-2', isSelected && '-mx-2 rounded-md bg-zinc-50 px-2 ring-1 ring-zinc-900/10 dark:bg-white/10 dark:ring-white/10')}
            data-row={row.kind}
            data-status={row.status}
            data-selected={isSelected || undefined}
        >
            <div className={cn('col-span-2 min-w-0 @2xl:col-span-1', indent[row.depth])}>
                <div className="flex min-w-0 items-baseline gap-1.5">
                    {row.depth > 0 && (
                        <span aria-hidden="true" className="text-zinc-400 dark:text-zinc-500">
                            ↳
                        </span>
                    )}
                    {href ? (
                        <Link href={href} className="min-w-0 truncate underline-offset-4 hover:underline">
                            {title}
                        </Link>
                    ) : row.entryId && onSelect ? (
                        <button
                            type="button"
                            aria-pressed={isSelected}
                            onClick={() => onSelect(row.entryId!)}
                            className="min-w-0 truncate rounded-sm text-start underline-offset-4 hover:underline"
                        >
                            {title}
                            <span className="sr-only">, {row.subtitle}</span>
                        </button>
                    ) : (
                        title
                    )}
                </div>
                <div className={cn('flex flex-wrap items-center gap-x-2 text-xs', row.depth > 0 && 'ps-4')}>
                    <span className="text-zinc-500 dark:text-zinc-400">{row.subtitle}</span>
                    <StatusWord status={row.status} />
                </div>
            </div>

            <div className="min-w-0">
                {span && row.from && row.to ? (
                    <DurationBar
                        span={span}
                        segments={[{ from: row.from, to: row.to, variant: row.open ? 'waiting' : 'work', open: row.open, tone: toneFor(row.status), label: row.subtitle }]}
                    />
                ) : (
                    <span className="text-xs text-zinc-500 dark:text-zinc-400">{row.missing ?? 'No times recorded.'}</span>
                )}
            </div>

            <div className="text-end text-sm">
                {row.durationMs !== null ? (
                    <Duration ms={row.durationMs} final={!row.open} />
                ) : (
                    <span className="text-zinc-500 dark:text-zinc-400">
                        <span aria-hidden="true">—</span>
                        <span className="sr-only">no duration recorded</span>
                    </span>
                )}
            </div>

            {(row.error || row.trace || row.status === 'interrupted') && (
                <div className={cn('col-span-full flex min-w-0 flex-col gap-1 text-sm', indent[row.depth], row.depth > 0 && '@2xl:ps-4')}>
                    {row.status === 'interrupted' && (
                        <p className="text-xs text-zinc-600 dark:text-zinc-300" data-interrupted="">
                            Spinto saw this try start, and its worker’s job ended before the try did. The runtime doesn’t count such a try, so the step ran
                            more often than its count of tries says.
                        </p>
                    )}
                    {row.error && <ErrorLine error={row.error} />}
                    {row.trace && (
                        <span className="flex flex-wrap items-center gap-x-2 text-xs text-zinc-500 dark:text-zinc-400">
                            Trace <TraceLinkView trace={row.trace} />
                        </span>
                    )}
                </div>
            )}
        </div>
    );
}
