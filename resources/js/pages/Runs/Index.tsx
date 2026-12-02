import { ResourceList, type ListPageProps } from '../../components/admin';
import { ExportControl } from '../../components/export/ExportControl';
import { pageFilters } from '../../components/export/sections';

/** Every run in the store, newest first: search by run ID prefix or attribute value, filter by status, workflow and time. */
export default function RunsIndex(props: ListPageProps) {
    return (
        <ResourceList
            props={props}
            title="Runs"
            description="Every run the workflow store holds, newest first."
            noun="runs"
            caption="Runs, newest first"
            actions={<ExportControl kind="runs" noun="runs" filters={pageFilters(props.table.filters, props.filters)} />}
            searchPlaceholder="Run ID prefix or attribute value"
        />
    );
}
