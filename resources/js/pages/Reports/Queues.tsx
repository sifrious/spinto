import { Text } from '../../kit';
import { usePage } from '@inertiajs/react';
import type { FailedJob, Report, SharedProps, Table } from '../../contracts/spinto';
import { MoreRows, ReportDocument, ReportSection, ReportTable } from '../../components/export/ReportDocument';
import { ReportLayout } from '../../components/export/ReportLayout';
import { PAYLOADS } from '../../components/export/sections';
import { CloudPointer } from '../../components/platform/Cloud';
import { batchCells } from '../../components/queues/Batches';
import { failedJobCells } from '../../components/queues/FailedJobs';
import { queueDepthCells } from '../../components/queues/QueueDepth';
import { sentence, withCode } from '../../components/ui';
import { PayloadInspector } from '../../components/workflows/inspector/PayloadInspector';

/** The props `src/dashboard/handlers/exports.rs` renders for the queues. */
export type QueuesReportProps = {
    report: Report;
    tables: { queues: Table; failedJobs: Table; batches: Table };
};

/**
 * The queues on paper (SPEC R80, R83): each queue's depth as its driver reports it, the failed jobs, their payloads
 * when the export includes them, and the batches, in the pages' own tables. The dashboard's command hints stay on the
 * dashboard: a report records what happened, it isn't a runbook.
 */
export default function QueuesReport({ report, tables }: QueuesReportProps) {
    const base = usePage<SharedProps>().props.spinto?.path ?? '/spinto';
    const { queues, failedJobs, batches } = report.records;
    const page = failedJobs?.page.state === 'value' ? failedJobs.page.value : null;
    const payloads = report.sections.some((section) => section.key === PAYLOADS);

    return (
        <ReportDocument report={report} back={{ href: `${base}/queues`, label: 'Back to queues' }}>
            {queues && (
                <ReportSection
                    id="queues"
                    title="Queue depth"
                    description="Each configured connection’s queue, with the counts its driver reported. ≈ marks a count the driver estimates, stale an earlier answer with its time; a driver that keeps no count says so instead of showing zero."
                >
                    <ReportTable table={tables.queues} rows={queues} caption="Queues, by connection" cells={queueDepthCells} />
                </ReportSection>
            )}

            {failedJobs && (
                <ReportSection id="failedJobs" title="Failed jobs" description="Jobs that failed for good, newest first, with the first line of each error.">
                    {page && (
                        <CloudPointer
                            cloud={failedJobs.cloud}
                            heading="Laravel Cloud keeps the cloud connection’s failed jobs"
                            body="Jobs that fail on Cloud’s managed queues are kept in Cloud, not in the failed jobs table, so they aren’t listed here."
                        />
                    )}
                    {page ? (
                        <>
                            <ReportTable
                                table={tables.failedJobs}
                                rows={page.items}
                                caption="Failed jobs, newest first"
                                cells={failedJobCells}
                                empty="No failed jobs match these filters."
                            />
                            <MoreRows page={page} noun="failed jobs" />
                        </>
                    ) : (
                        <Text size="sm">{'reason' in failedJobs.page ? withCode(sentence(failedJobs.page.reason)) : 'Spinto can’t list failed jobs here.'}</Text>
                    )}
                </ReportSection>
            )}

            {payloads && page && (
                <ReportSection
                    id="payloads"
                    title="Failed job payloads"
                    description="Each failed job’s payload after the payload policy. Context values are never included, and hidden context isn’t named."
                    // The first payload prints on the heading's page; each payload keeps its title with its value.
                    lead={page.items.length > 0 ? <JobPayload job={page.items[0]!} /> : <Text size="sm">No failed jobs, so no payloads.</Text>}
                >
                    {page.items.length > 1 && (
                        <div className="space-y-6">
                            {page.items.slice(1).map((job) => (
                                <JobPayload key={job.id} job={job} />
                            ))}
                        </div>
                    )}
                </ReportSection>
            )}

            {batches && (
                <ReportSection id="batches" title="Batches" description="Batches of queued jobs, newest first, with their state and counts as the batch record keeps them.">
                    <ReportTable table={tables.batches} rows={batches.items} caption="Batches, newest first" cells={batchCells} empty="No batches yet." />
                    <MoreRows page={batches} noun="batches" />
                </ReportSection>
            )}
        </ReportDocument>
    );
}

/** A failed job's payload, its title kept with its value on one page when it fits. */
function JobPayload({ job }: { job: FailedJob }) {
    return (
        <div className="break-inside-avoid rounded-xl border border-zinc-200 p-5" data-job-payload={job.id}>
            <PayloadInspector title={`${job.name.state === 'value' ? job.name.value : 'Unnamed job'} · ${job.jobId}`} payload={job.payload} />
        </div>
    );
}

QueuesReport.layout = ReportLayout;
