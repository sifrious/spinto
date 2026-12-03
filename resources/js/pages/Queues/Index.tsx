import { useLiveReload } from '../../components/admin';
import { ExportControl } from '../../components/export/ExportControl';
import { QueuesTable } from '../../components/queues/QueueDepth';
import { ConnectionStatus, PageHeader } from '../../components/ui';
import type { QueueDepth, Table } from '../../contracts/spinto';

/** The props `src/dashboard/handlers/queues.rs` renders. */
export type QueuesPageProps = {
    table: Table;
    pollSeconds: number;
    rows: QueueDepth[];
};

/** Each configured connection's queue, with the counts its driver reports (SPEC R20, R120). */
export default function QueuesIndex({ table, pollSeconds, rows }: QueuesPageProps) {
    const live = useLiveReload(['rows'], pollSeconds);

    return (
        <>
            <PageHeader
                title="Queues"
                description="Each configured connection’s queue, with the counts its driver reports. An estimate is marked approximate, an earlier answer stale, and a count the driver doesn’t keep says so instead of showing zero."
                actions={
                    <>
                        <ExportControl kind="queues" noun="queues" />
                        <ConnectionStatus state={live.state} updatedAt={live.updatedAt} intervalSeconds={live.intervalSeconds} reason={live.reason} />
                    </>
                }
            />
            <QueuesTable table={table} rows={rows} />
        </>
    );
}
