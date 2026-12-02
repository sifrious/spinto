import { ResourceList, type ListPageProps } from '@/components/admin';

/** Runs that failed, newest first, with the error the runtime stored. */
export default function FailuresIndex(props: ListPageProps) {
    return (
        <ResourceList
            props={props}
            title="Failures"
            description="Runs whose status is failed, newest first, with the first line of the error the runtime stored. A step that failed and will be tried again leaves its run waiting, not failed: those runs are on the Waiting page."
            noun="failed runs"
            caption="Failed runs, newest first"
            searchPlaceholder="Run ID prefix or attribute value"
        />
    );
}
