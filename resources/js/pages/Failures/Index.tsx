import { ResourceList, type ListPageProps } from '../../components/admin';
import { ExportControl } from '../../components/export/ExportControl';
import { pageFilters } from '../../components/export/sections';

/** Runs that failed, or have a step that failed for good, newest first, with the error the runtime stored. */
export default function FailuresIndex(props: ListPageProps) {
    return (
        <ResourceList
            props={props}
            title="Failures"
            description="Runs that failed, or that have a step that failed for good, newest first, with the first line of the error the runtime stored. A step that failed and will be tried again leaves its run waiting: those runs are on the Waiting page."
            noun="failed runs"
            caption="Failed runs, newest first"
            actions={<ExportControl kind="failures" noun="failed runs" filters={pageFilters(props.table.filters, props.filters)} />}
            searchPlaceholder="Run ID prefix or attribute value"
        />
    );
}
