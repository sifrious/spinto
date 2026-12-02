import { ResourceList, type ListPageProps } from '../../components/admin';
import { ExportControl } from '../../components/export/ExportControl';
import { batchCells } from '../../components/queues/Batches';
import type { BatchFilters, BatchSummary } from '../../contracts/spinto';

/** Batches, newest first, each with its state and its exact counts (SPEC R22). */
export default function BatchesIndex(props: ListPageProps<BatchSummary, BatchFilters>) {
    return (
        <ResourceList
            props={props}
            title="Batches"
            description="Batches of queued jobs, newest first, with their state and counts as the batch record keeps them. A failed job counts as pending until a retry succeeds."
            noun="batches"
            caption="Batches, newest first"
            cells={batchCells}
            actions={<ExportControl kind="queues" noun="batches" sections={['batches']} />}
        />
    );
}
