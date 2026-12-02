import { Breadcrumbs, Heading, Table } from '@fluxui-dev/react';
import type { ReactNode } from 'react';
import { ActionCommands, TableSection } from '../admin';
import { Identifier, KnownValue, Meta, StatCard, StatusBadge, StatusCounts, Time } from '../ui';
import { EvidencePanel } from '../workflows/inspector/EvidencePanel';
import { Section, SectionLevel } from '../workflows/inspector/Section';
import { jobHref } from '../jobs/links';
import type { BatchDetail, BatchSummary } from './types';

const number = new Intl.NumberFormat('en');

/**
 * A batch's progress in its own counts: "9 of 12 processed · 2 pending · 1 failed". Exact numbers from the batch
 * record, never a percentage. A failed job counts as pending until a retry succeeds, as the runtime counts it.
 */
export function BatchProgress({ batch }: { batch: Pick<BatchSummary, 'totalJobs' | 'processedJobs' | 'pendingJobs' | 'failedJobs'> }) {
    return (
        <span className="flex flex-wrap gap-x-2 gap-y-0.5 text-sm" data-progress="">
            <span className="whitespace-nowrap">
                <span className="text-zinc-900 tabular-nums dark:text-white">{number.format(batch.processedJobs)}</span>
                <span className="text-zinc-500 dark:text-zinc-400"> of {number.format(batch.totalJobs)} processed</span>
            </span>
            {batch.pendingJobs > 0 && (
                <span className="whitespace-nowrap text-zinc-500 tabular-nums dark:text-zinc-400">· {number.format(batch.pendingJobs)} pending</span>
            )}
            {batch.failedJobs > 0 && <span className="whitespace-nowrap text-tone-danger tabular-nums">· {number.format(batch.failedJobs)} failed</span>}
        </span>
    );
}

/** The batch's name, or its ID when it has none. */
export function BatchName({ batch }: { batch: Pick<BatchSummary, 'id' | 'name'> }) {
    return batch.name.state === 'value' ? (
        <span className="font-medium text-zinc-900 dark:text-white">{batch.name.value}</span>
    ) : (
        <span className="text-zinc-500 italic dark:text-zinc-400">unnamed batch</span>
    );
}

/** The cells a batch table draws itself, by column key. */
export const batchCells: Partial<Record<string, (row: BatchSummary) => ReactNode>> = {
    name: (row) => <BatchName batch={row} />,
    progress: (row) => <BatchProgress batch={row} />,
};

/**
 * One batch: its state, its counts as the batch record keeps them, its member jobs, the commands that act on it, and
 * the checks that tie the page to the runtime's own reading of the batch (SPEC R22).
 */
export function BatchDetailView({ detail, base, connection }: { detail: BatchDetail; base: string; connection?: ReactNode }) {
    const { batch, members } = detail;
    const ended = batch.state === 'cancelled' ? batch.cancelledAt : batch.finishedAt;

    return (
        <div className="space-y-8" data-batch={batch.id}>
            <header className="space-y-4">
                <Breadcrumbs>
                    <Breadcrumbs.Item href={`${base}/batches`}>Batches</Breadcrumbs.Item>
                    <Breadcrumbs.Item>{batch.name.state === 'value' ? batch.name.value : 'Unnamed batch'}</Breadcrumbs.Item>
                </Breadcrumbs>
                <div className="flex flex-wrap items-start justify-between gap-4">
                    <div className="min-w-0 space-y-1.5">
                        <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                            <Heading size="xl" level={1} className="break-all">
                                {batch.name.state === 'value' ? batch.name.value : 'Unnamed batch'}
                            </Heading>
                            <StatusBadge status={batch.state} size="base" />
                        </div>
                        <Identifier value={batch.id} label="batch ID" full />
                    </div>
                    {connection}
                </div>
                <dl className="grid grid-cols-2 gap-x-6 gap-y-3 text-sm sm:flex sm:flex-wrap sm:gap-x-10">
                    <Meta label="Created">
                        <Time value={batch.createdAt} format="date" field="job_batches.created_at" />
                    </Meta>
                    <Meta label={batch.state === 'cancelled' ? 'Cancelled' : 'Finished'}>
                        <KnownValue value={ended} reason="inline">
                            {(at) => (
                                <Time value={at} format="date" field={batch.state === 'cancelled' ? 'job_batches.cancelled_at' : 'job_batches.finished_at'} />
                            )}
                        </KnownValue>
                    </Meta>
                    <Meta label="On a failure">
                        <KnownValue value={batch.allowFailures}>{(allow) => (allow ? 'keeps going' : 'cancels the batch')}</KnownValue>
                    </Meta>
                </dl>
            </header>

            <section aria-label="Counts" className="grid grid-cols-2 gap-3 lg:grid-cols-4">
                <StatCard label="Total" value={batch.totalJobs} counts="Jobs in the batch, from job_batches.total_jobs." />
                <StatCard label="Processed" value={batch.processedJobs} tone="success" counts="Jobs that succeeded: job_batches.total_jobs minus job_batches.pending_jobs." />
                <StatCard
                    label="Pending"
                    value={batch.pendingJobs}
                    tone="info"
                    counts="Jobs still to run: job_batches.pending_jobs minus the failed jobs it also counts."
                />
                <StatCard
                    label="Failed"
                    value={batch.failedJobs}
                    tone={batch.failedJobs > 0 ? 'danger' : 'neutral'}
                    counts="Jobs the batch counts as failed, from job_batches.failed_jobs."
                />
            </section>

            <SectionLevel level={2}>
                <div className="grid gap-10 lg:grid-cols-[minmax(0,1fr)_22rem] xl:grid-cols-[minmax(0,1fr)_26rem]">
                    <Section title="Member jobs" aside={<StatusCounts counts={detail.membersByStatus} />}>
                        {members.length > 0 ? (
                            <TableSection label="Member jobs">
                                <Table bleed className="text-sm">
                                    <caption className="sr-only">Member jobs, in dispatch order</caption>
                                    <Table.Columns>
                                        <Table.Column scope="col" className="text-xs font-medium tracking-wide text-zinc-500 dark:text-zinc-400">
                                            Job
                                        </Table.Column>
                                        <Table.Column scope="col" className="text-xs font-medium tracking-wide text-zinc-500 dark:text-zinc-400">
                                            Status
                                        </Table.Column>
                                    </Table.Columns>
                                    <Table.Rows>
                                        {members.map((member) => (
                                            <Table.Row key={member.jobId}>
                                                <Table.Cell className="py-2">
                                                    <Identifier value={member.jobId} label="job ID" href={jobHref(base, member.jobId)} />
                                                </Table.Cell>
                                                <Table.Cell className="py-2">
                                                    <StatusBadge status={member.status} raw={member.statusRaw} />
                                                </Table.Cell>
                                            </Table.Row>
                                        ))}
                                    </Table.Rows>
                                </Table>
                            </TableSection>
                        ) : (
                            <p className="text-sm text-zinc-500 dark:text-zinc-400">The batch has no member jobs recorded.</p>
                        )}
                        {members.length < batch.totalJobs && members.length > 0 && (
                            <p className="text-xs text-zinc-500 dark:text-zinc-400">
                                The first {number.format(members.length)} of {number.format(batch.totalJobs)}, in dispatch order. The counts above cover every
                                member.
                            </p>
                        )}
                    </Section>
                    <aside className="min-w-0 space-y-8" aria-label="Commands and evidence">
                        <Section title="Commands">
                            <ActionCommands actions={detail.actions} />
                        </Section>
                        <EvidencePanel checks={detail.evidence} rows={[{ record: 'Batch', provenance: batch.provenance }]} />
                    </aside>
                </div>
            </SectionLevel>
        </div>
    );
}
