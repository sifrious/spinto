import { Button, Heading, Radio, Skeleton, Table, Text } from '../kit';
import { ArrowRightIcon } from '../kit/icons';
import { Deferred, Link, router, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';
import { BoundsNotice, ReadErrorCallout, ResourceTable, useLiveReload, withQuery, type Outcome } from '../components/admin';
import { ConnectionStatus, Duration, EmptyState, KnownValue, labelFor, PageHeader, StatCard, StatCardSkeleton, toneDot, toneFor, cn } from '../components/ui';
import type { FilterOption, Overview as OverviewRecord, Panel, StatWidget, Table as TableSchema, WorkflowTotals } from '../contracts/spinto';

export type OverviewData = {
    overview: OverviewRecord;
    stats: StatWidget[];
};

export type OverviewPageProps = {
    range: string;
    ranges: FilterOption[];
    pollSeconds: number;
    runsTable: TableSchema;
    failuresTable: TableSchema;
    /** Deferred: the page paints before the store is counted. */
    overview?: Outcome<OverviewData>;
    spinto: Panel;
};

// Counted over the selected range; every other stat counts runs as they are right now.
const rangeStats = new Set(['failed', 'completed', 'cancelled']);

const rangeProse: Record<string, string> = {
    '1h': 'in the last hour',
    '24h': 'in the last 24 hours',
    '7d': 'in the last 7 days',
    '30d': 'in the last 30 days',
    all: 'at any time',
};

/** Counts and durations from the store: what is running and waiting now, and what failed and finished in a range. */
export default function Overview({ range, ranges, pollSeconds, runsTable, failuresTable, overview, spinto }: OverviewPageProps) {
    const { url } = usePage();
    const live = useLiveReload(['overview'], pollSeconds);
    const during = rangeProse[range] ?? `in ${ranges.find((option) => option.value === range)?.label ?? range}`;

    return (
        <>
            <PageHeader
                title="Overview"
                description="What the workflow store holds right now, and how runs created in the selected range ended."
                actions={
                    <>
                        <ConnectionStatus state={live.state} updatedAt={live.updatedAt} intervalSeconds={live.intervalSeconds} reason={live.reason} />
                        <Radio.Group
                            variant="segmented"
                            size="sm"
                            value={range}
                            aria-label="Time range"
                            onValueChange={(value) => router.get(withQuery(url, { range: String(value) }), {}, { preserveState: true, preserveScroll: true })}
                        >
                            {ranges.map((option) => (
                                <Radio key={option.value} value={option.value} label={option.label} />
                            ))}
                        </Radio.Group>
                    </>
                }
            />

            <Deferred data="overview" fallback={<OverviewSkeleton />}>
                {overview?.state === 'error' ? (
                    <ReadErrorCallout error={overview.error} />
                ) : overview?.state === 'ok' ? (
                    <OverviewBody data={overview.value} during={during} runsTable={runsTable} failuresTable={failuresTable} panel={spinto} />
                ) : (
                    <OverviewSkeleton />
                )}
            </Deferred>
        </>
    );
}

function OverviewBody({ data, during, runsTable, failuresTable, panel }: { data: OverviewData; during: string; runsTable: TableSchema; failuresTable: TableSchema; panel: Panel }) {
    const { overview, stats } = data;
    const now = stats.filter((stat) => !rangeStats.has(stat.key));
    const inRange = stats.filter((stat) => rangeStats.has(stat.key));
    // Past the sample, the count is the sample's size, not how many runs finished.
    const sampled = overview.bounds?.some((bound) => bound.id === 'durations') ?? false;
    const rangeHeading = overview.range === 'all' ? 'All runs' : `Created ${during}`;

    return (
        <div className="flex flex-col gap-10">
            <BoundsNotice bounds={overview.bounds} />

            <div className="grid gap-6 xl:grid-cols-[4fr_3fr]">
                <StatGroup heading="Right now" stats={now} className="grid-cols-2 sm:grid-cols-4" />
                <StatGroup heading={rangeHeading} stats={inRange} className="grid-cols-3" />
            </div>

            <Section heading="Durations" description={`${sampled ? `The newest ${number.format(overview.durations.count)} runs` : 'Runs'} that finished ${during}, from creation to finish.`}>
                <dl className="grid grid-cols-2 gap-x-8 gap-y-4 sm:grid-cols-5">
                    <Figure label="Median (p50)">
                        <KnownValue value={overview.durations.p50Ms}>{(ms) => <Duration ms={ms} figure className={figure} />}</KnownValue>
                    </Figure>
                    <Figure label="p95">
                        <KnownValue value={overview.durations.p95Ms}>{(ms) => <Duration ms={ms} figure className={figure} />}</KnownValue>
                    </Figure>
                    <Figure label="Longest">
                        <KnownValue value={overview.durations.maxMs}>{(ms) => <Duration ms={ms} figure className={figure} />}</KnownValue>
                    </Figure>
                    <Figure label={sampled ? 'Runs measured' : 'Finished runs'}>
                        <span className={figure}>{number.format(overview.durations.count)}</span>
                    </Figure>
                    <Figure label="Steps tried more than once">
                        <span className={figure}>{number.format(overview.retriedSteps)}</span>
                    </Figure>
                </dl>
            </Section>

            <Section heading="Recent failures" action={<ViewAll href={`${panel.path}/failures`}>All failures</ViewAll>}>
                <Box>
                    {overview.recentFailures.length > 0 ? (
                        <ResourceTable table={failuresTable} rows={overview.recentFailures} caption="Recent failures" sticky={false} />
                    ) : (
                        <EmptyState heading="No failed runs" body={failuresTable.emptyState.body} className="py-8" />
                    )}
                </Box>
            </Section>

            <Section heading="Recent runs" action={<ViewAll href={`${panel.path}/runs`}>All runs</ViewAll>}>
                <Box>
                    {overview.recentRuns.length > 0 ? (
                        <ResourceTable table={runsTable} rows={overview.recentRuns} caption="Recent runs" sticky={false} />
                    ) : (
                        <EmptyState heading={runsTable.emptyState.heading} body={runsTable.emptyState.body} className="py-8" />
                    )}
                </Box>
            </Section>

            <Section heading="By workflow" description={`Runs of each workflow created ${during}, by status.`}>
                <Box>
                    {overview.workflows.length > 0 ? (
                        <WorkflowTotalsTable workflows={overview.workflows} panel={panel} />
                    ) : (
                        <EmptyState heading="No workflows in this range" body="Runs appear here once the store records them." className="py-8" />
                    )}
                </Box>
            </Section>

            <details className="group rounded-xl border border-zinc-200 px-4 py-3 text-sm dark:border-zinc-700">
                <summary className="cursor-pointer font-medium text-zinc-800 select-none dark:text-zinc-100">About these numbers</summary>
                <ul className="mt-3 flex list-disc flex-col gap-1.5 ps-5 text-zinc-600 dark:text-zinc-300">
                    {overview.aggregation.map((line) => (
                        <li key={line}>{line}</li>
                    ))}
                </ul>
            </details>
        </div>
    );
}

const number = new Intl.NumberFormat('en');

const figure = 'text-xl font-semibold tracking-tight text-zinc-900 tabular-nums dark:text-white';

function StatGroup({ heading, stats, className }: { heading: string; stats: StatWidget[]; className: string }) {
    if (stats.length === 0) return null;

    return (
        <section aria-label={heading}>
            <h2 className="mb-2 text-xs font-medium tracking-wide text-zinc-500 uppercase dark:text-zinc-400">{heading}</h2>
            <div className={cn('grid gap-3', className)}>
                {stats.map((stat) => (
                    <StatCard key={stat.key} label={stat.label} value={stat.value} counts={stat.counts} tone={stat.tone} href={stat.href} />
                ))}
            </div>
        </section>
    );
}

function Section({ heading, description, action, children }: { heading: string; description?: string; action?: ReactNode; children: ReactNode }) {
    return (
        <section aria-label={heading}>
            <div className="mb-3 flex flex-wrap items-end justify-between gap-2">
                <div>
                    <Heading level={2} size="lg">
                        {heading}
                    </Heading>
                    {description && <Text className="mt-0.5">{description}</Text>}
                </div>
                {action}
            </div>
            {children}
        </section>
    );
}

function Box({ children }: { children: ReactNode }) {
    return <div className="overflow-hidden rounded-xl border border-zinc-200 bg-white px-4 [--ui-bleed:1rem] dark:border-zinc-700 dark:bg-zinc-900">{children}</div>;
}

function Figure({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div className="flex flex-col justify-between gap-1">
            <dt className="text-sm text-zinc-500 dark:text-zinc-400">{label}</dt>
            <dd>{children}</dd>
        </div>
    );
}

function ViewAll({ href, children }: { href: string; children: ReactNode }) {
    return (
        <Button size="sm" variant="ghost" iconTrailing={ArrowRightIcon} href={href} inset="right">
            {children}
        </Button>
    );
}

const statusOrder = ['running', 'waiting', 'pending', 'completed', 'failed', 'cancelled'];

function WorkflowTotalsTable({ workflows, panel }: { workflows: WorkflowTotals[]; panel: Panel }) {
    // Statuses some workflow has runs in; the reader lists every status, zeros included.
    const present = new Set(workflows.flatMap((workflow) => Object.entries(workflow.byStatus).filter(([, count]) => count > 0).map(([status]) => status)));
    const statuses = [...statusOrder.filter((status) => present.has(status)), ...[...present].filter((status) => !statusOrder.includes(status)).sort()];

    return (
        <Table bleed className="relative">
            <caption className="sr-only">Runs of each workflow, by status</caption>
            <Table.Columns>
                <Table.Column scope="col" className="py-2.5 text-xs font-medium tracking-wide text-zinc-500 dark:text-zinc-400">
                    Workflow
                </Table.Column>
                {statuses.map((status) => (
                    <Table.Column key={status} scope="col" align="end" className="py-2.5 text-xs font-medium tracking-wide text-zinc-500 dark:text-zinc-400">
                        <span className="inline-flex items-center gap-1.5">
                            <span aria-hidden="true" className={cn('size-1.5 rounded-full', toneDot[toneFor(status)])} />
                            {labelFor(status)}
                        </span>
                    </Table.Column>
                ))}
                <Table.Column scope="col" align="end" className="py-2.5 text-xs font-medium tracking-wide text-zinc-500 dark:text-zinc-400">
                    Total
                </Table.Column>
            </Table.Columns>
            <Table.Rows>
                {workflows.map((workflow) => (
                    <Table.Row key={workflow.workflow}>
                        <Table.Cell className="py-2">
                            <Link href={`${panel.path}/runs?workflow=${encodeURIComponent(workflow.workflow)}`} className="font-medium text-zinc-900 underline-offset-4 hover:underline dark:text-white">
                                {workflow.workflow}
                            </Link>
                        </Table.Cell>
                        {statuses.map((status) => (
                            <Table.Cell key={status} align="end" className="py-2 tabular-nums">
                                {workflow.byStatus[status] ? number.format(workflow.byStatus[status]) : <span className="text-zinc-400 dark:text-zinc-500">0</span>}
                            </Table.Cell>
                        ))}
                        <Table.Cell align="end" className="py-2 font-medium text-zinc-900 tabular-nums dark:text-white">
                            {number.format(Object.values(workflow.byStatus).reduce((sum, count) => sum + count, 0))}
                        </Table.Cell>
                    </Table.Row>
                ))}
            </Table.Rows>
        </Table>
    );
}

function OverviewSkeleton() {
    return (
        <div role="status" className="flex flex-col gap-10" aria-busy="true" aria-label="Counting runs in the workflow store">
            <div className="grid gap-6 xl:grid-cols-[2fr_1fr]">
                <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
                    {['Running', 'Awaiting resume', 'Sleeping', 'Retry scheduled'].map((label) => (
                        <StatCardSkeleton key={label} label={label} />
                    ))}
                </div>
                <div className="grid grid-cols-2 gap-3">
                    {['Failed', 'Completed'].map((label) => (
                        <StatCardSkeleton key={label} label={label} />
                    ))}
                </div>
            </div>
            <Skeleton.Group animate="pulse" className="flex flex-col gap-3">
                <Skeleton.Line className="w-40" />
                <Skeleton className="h-40 w-full rounded-xl" />
            </Skeleton.Group>
        </div>
    );
}
