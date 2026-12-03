import { BoundsNotice, ReadErrorCallout, ResourceFilters, useLiveReload, type Outcome } from '../../components/admin';
import { JobAttemptsTable, TracingCallout, type TracingStatus } from '../../components/traces/JobAttempts';
import { ConnectionStatus, PageHeader } from '../../components/ui';
import type { JobAttempt, Paginated, ReadBound, Table } from '../../contracts/spinto';

/** The props `src/dashboard/handlers/observed.rs` renders. */
export type TracesPageProps = {
    table: Table;
    pollSeconds: number;
    tracing: TracingStatus;
    /** What a limit left out of the filters' options. */
    filterBounds?: ReadBound[];
    rows: Outcome<Paginated<JobAttempt>>;
};

/** Job attempts Spinto observed, newest first, with their outcomes and trace links (SPEC R23, R30, R31). */
export default function TracesIndex({ table, pollSeconds, tracing, filterBounds = [], rows }: TracesPageProps) {
    const live = useLiveReload(['rows'], pollSeconds);

    return (
        <>
            <PageHeader
                title="Traces"
                description="Job attempts Spinto’s observer saw, newest first, each with its outcome, duration and trace. Open one for the job’s history and the runs it advanced."
                actions={<ConnectionStatus state={live.state} updatedAt={live.updatedAt} intervalSeconds={live.intervalSeconds} reason={live.reason} />}
            />
            <div className="space-y-6">
                <TracingCallout tracing={tracing} />
                <ResourceFilters filters={table.filters} label="Filter job attempts" />
                <BoundsNotice bounds={filterBounds} />
                {rows.state === 'error' ? (
                    <ReadErrorCallout error={rows.error} />
                ) : (
                    <>
                        <BoundsNotice bounds={rows.value.bounds} />
                        <JobAttemptsTable table={table} page={rows.value} />
                    </>
                )}
            </div>
        </>
    );
}
