import { ReadErrorCallout, ResourceFilters, useLiveReload, type Outcome } from '../../components/admin';
import { ExportControl } from '../../components/export/ExportControl';
import { FailedJobsTable } from '../../components/queues/FailedJobs';
import { ConnectionStatus, PageHeader } from '../../components/ui';
import type { FailedJobs, Table } from '../../contracts/spinto';

/** The props `src/dashboard/handlers/queues.rs` renders. */
export type FailedJobsPageProps = {
    table: Table;
    pollSeconds: number;
    jobs: Outcome<FailedJobs>;
};

/** Jobs that failed for good, newest first, and the commands that retry or delete them (SPEC R21). */
export default function FailedJobsIndex({ table, pollSeconds, jobs }: FailedJobsPageProps) {
    const live = useLiveReload(['jobs'], pollSeconds);

    return (
        <>
            <PageHeader
                title="Failed jobs"
                description="Jobs that failed for good, newest first, with the first line of each error. Spinto only reads them: each job, and the list as a whole, shows the command that retries or deletes it."
                actions={
                    <>
                        <ExportControl kind="queues" noun="failed jobs" filters={table.filters} sections={['failedJobs']} />
                        <ConnectionStatus state={live.state} updatedAt={live.updatedAt} intervalSeconds={live.intervalSeconds} reason={live.reason} />
                    </>
                }
            />
            <ResourceFilters filters={table.filters} label="Filter failed jobs" searchPlaceholder="Queue name" />
            {jobs.state === 'error' ? <ReadErrorCallout error={jobs.error} /> : <FailedJobsTable table={table} jobs={jobs.value} />}
        </>
    );
}
