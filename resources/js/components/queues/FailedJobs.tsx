import { Breadcrumbs, Heading } from '@fluxui-dev/react';
import { CloudIcon } from '@fluxui-dev/react/icons';
import { Link, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';
import type { Table } from '../../contracts/spinto';
import { ActionCommands, CursorPagination, ListEmpty, readTrail, ResourceTable, TableSection } from '../admin';
import { CloudButton, CloudPointer } from '../platform/Cloud';
import { EmptyState, Identifier, KnownValue, Meta, Mono, StatusBadge, Time, sentence, withCode } from '../ui';
import { ErrorInspector } from '../workflows/inspector/ErrorInspector';
import { EvidencePanel } from '../workflows/inspector/EvidencePanel';
import { PayloadInspector } from '../workflows/inspector/PayloadInspector';
import { Section, SectionLevel } from '../workflows/inspector/Section';
import { jobHref } from '../jobs/links';
import type { FailedJob, FailedJobs } from './types';

/** The job's name as the queue stored it, or that its payload names none. */
export function JobName({ name }: { name: FailedJob['name'] }) {
    return (
        <KnownValue value={name} labels={{ unsupported: 'unnamed job', unknown: 'unnamed job' }}>
            {(value) => <Mono className="text-zinc-900 dark:text-white">{value}</Mono>}
        </KnownValue>
    );
}

/** `default` on `database`: the queue first, then its connection. */
export function JobQueue({ job }: { job: Pick<FailedJob, 'queue' | 'connection'> }) {
    return (
        <span className="whitespace-nowrap">
            <Mono>{job.queue}</Mono> <span className="text-xs text-zinc-500 dark:text-zinc-400">on {job.connection}</span>
        </span>
    );
}

/** The cells a failed-jobs table draws itself, by column key. */
export const failedJobCells: Partial<Record<string, (row: FailedJob) => ReactNode>> = {
    name: (row) => <JobName name={row.name} />,
    queue: (row) => <JobQueue job={row} />,
};

/**
 * Jobs that failed for good, newest first, from the `failed_jobs` table, with a pointer to Laravel Cloud for the
 * managed queues' failed jobs it keeps instead, and the commands that act on every failed job (SPEC R21, R51). Where
 * Cloud keeps the jobs, the list says so and links there; it is never an empty list.
 */
export function FailedJobsTable({ table, jobs }: { table: Table; jobs: FailedJobs }) {
    const { url } = usePage();

    return (
        <div className="space-y-6">
            {jobs.page.state === 'value' && (
                <CloudPointer
                    cloud={jobs.cloud}
                    heading="Laravel Cloud keeps the cloud connection’s failed jobs"
                    body="Jobs that fail on Cloud’s managed queues are kept in Cloud, not in the failed jobs table, so they aren’t listed here."
                />
            )}

            <TableSection label="Failed jobs">
                {jobs.page.state === 'value' ? (
                    <>
                        {jobs.page.value.items.length > 0 ? (
                            <ResourceTable table={table} rows={jobs.page.value.items} caption="Failed jobs, newest first" cells={failedJobCells} />
                        ) : (
                            <ListEmpty table={table} noun="failed jobs" paged={readTrail(url).cursor !== null} url={url} />
                        )}
                        <CursorPagination page={jobs.page.value} noun="failed jobs" className="border-t border-zinc-800/10 pb-3 dark:border-white/15" />
                    </>
                ) : jobs.cloud.state === 'value' ? (
                    <EmptyState
                        icon={CloudIcon}
                        heading="Kept by Laravel Cloud"
                        body={'reason' in jobs.page ? withCode(sentence(jobs.page.reason)) : undefined}
                        action={<CloudButton link={jobs.cloud.value}>Open in Laravel Cloud</CloudButton>}
                    />
                ) : (
                    <EmptyState heading="Spinto can’t list failed jobs here" body={'reason' in jobs.page ? withCode(sentence(jobs.page.reason)) : undefined} />
                )}
            </TableSection>

            {jobs.actions.length > 0 && (
                <section aria-labelledby="failed-jobs-commands" className="max-w-2xl space-y-3">
                    <h2 id="failed-jobs-commands" className="text-sm font-medium text-zinc-900 dark:text-white">
                        For every failed job
                    </h2>
                    <ActionCommands actions={jobs.actions} />
                </section>
            )}
        </div>
    );
}

/**
 * One failed job: where it ran and when it failed, the error, the payload after the payload policy, and the exact
 * commands that retry or forget it. Context values are never shown; hidden context isn't even named.
 */
export function FailedJobDetail({ job, base }: { job: FailedJob; base: string }) {
    return (
        <div className="space-y-8" data-failed-job={job.id}>
            <header className="space-y-4">
                <Breadcrumbs>
                    <Breadcrumbs.Item href={`${base}/failed-jobs`}>Failed jobs</Breadcrumbs.Item>
                    <Breadcrumbs.Item>
                        <KnownValue value={job.name} labels={{ unsupported: 'Unnamed job' }} />
                    </Breadcrumbs.Item>
                </Breadcrumbs>
                <div className="min-w-0 space-y-1.5">
                    <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                        <Heading size="xl" level={1} className="break-all">
                            <KnownValue value={job.name} labels={{ unsupported: 'Unnamed job' }} />
                        </Heading>
                        <StatusBadge status="failed" size="base" />
                    </div>
                    <Identifier value={job.jobId} label="job ID" full />
                    <p className="text-sm">
                        <Link
                            href={jobHref(base, `${job.connection}:${job.jobId}`)}
                            className="font-medium text-(--color-accent-content) underline-offset-4 hover:underline"
                        >
                            Job history
                        </Link>
                        <span className="text-zinc-500 dark:text-zinc-400"> · every attempt Spinto observed, and the runs it advanced</span>
                    </p>
                </div>
                <dl className="grid grid-cols-2 gap-x-6 gap-y-3 text-sm sm:flex sm:flex-wrap sm:gap-x-10">
                    <Meta label="Failed">
                        <Time value={job.failedAt} format="date" field="failed_jobs.failed_at" />
                    </Meta>
                    <Meta label="Queue">
                        <JobQueue job={job} />
                    </Meta>
                    <Meta label="Batch">
                        <KnownValue value={job.batchId} labels={{ none: 'none' }}>
                            {(id) => (
                                <Link
                                    href={`${base}/batches/${encodeURIComponent(id)}`}
                                    className="font-mono text-[0.8125rem] text-zinc-900 underline-offset-4 hover:underline dark:text-white"
                                >
                                    {id.slice(0, 8)}…
                                </Link>
                            )}
                        </KnownValue>
                    </Meta>
                </dl>
            </header>

            <SectionLevel level={2}>
                <div className="grid gap-10 lg:grid-cols-[minmax(0,1fr)_22rem] xl:grid-cols-[minmax(0,1fr)_26rem]">
                    <div className="min-w-0 space-y-8">
                        <ErrorInspector title="Error" error={{ state: 'value', value: job.error }} />
                        <PayloadInspector title="Payload" payload={job.payload} />
                        <Section title="Context">
                            <KnownValue value={job.contextKeys} reason="below">
                                {(keys) =>
                                    keys.length === 0 ? (
                                        <p className="text-sm text-zinc-500 dark:text-zinc-400">The job was dispatched with no logged context.</p>
                                    ) : (
                                        <ul className="flex flex-wrap gap-1.5" aria-label="Context names">
                                            {keys.map((key) => (
                                                <li
                                                    key={key}
                                                    className="rounded bg-zinc-100 px-1.5 py-0.5 font-mono text-xs text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
                                                >
                                                    {key}
                                                </li>
                                            ))}
                                        </ul>
                                    )
                                }
                            </KnownValue>
                            <p className="text-xs text-zinc-500 dark:text-zinc-400">
                                Names only. Context values are never shown, and hidden context isn’t named.
                            </p>
                        </Section>
                    </div>
                    <aside className="min-w-0 space-y-8" aria-label="Commands and evidence">
                        <Section title="Commands">
                            <ActionCommands actions={job.actions} />
                        </Section>
                        <EvidencePanel checks={[]} rows={[{ record: 'Failed job', provenance: job.provenance }]} />
                    </aside>
                </div>
            </SectionLevel>
        </div>
    );
}
