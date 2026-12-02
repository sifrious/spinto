import { CheckBadgeIcon } from '@fluxui-dev/react/icons';
import { usePage } from '@inertiajs/react';
import { ReadErrorCallout, type Outcome } from '../../components/admin';
import { EmptyState, Mono, PageHeader } from '../../components/ui';
import { WorkflowResults } from '../../components/verification/Verification';
import type { SharedProps, WorkflowBehaviors } from '../../contracts/spinto';

/** The props `src/dashboard/handlers/verification.rs` renders. */
export type VerificationPageProps = {
    /** How many finished runs of each workflow are checked. */
    window: number;
    workflows: Outcome<WorkflowBehaviors[]>;
};

/**
 * Every expected behavior the application declares, on the newest finished runs of its workflow (SPEC R40, R41, R42). The
 * results are worked out when the page is read, by the same function the run page uses, and never stored. The page
 * doesn't poll: reload it to check again.
 */
export default function VerificationIndex({ window, workflows }: VerificationPageProps) {
    const base = usePage<SharedProps>().props.spinto.path;

    return (
        <>
            <PageHeader
                title="Verification"
                description={`The behaviors your application expects of its workflows, checked against the last ${window} finished runs per workflow: completed, failed or cancelled, newest first. Spinto checks them when you open this page, as each run’s page does, and stores nothing. A result never changes a run’s status. Reload to check again.`}
            />
            {workflows.state === 'error' ? (
                <ReadErrorCallout error={workflows.error} />
            ) : workflows.value.length === 0 ? (
                <EmptyState
                    icon={CheckBadgeIcon}
                    heading="No expected behaviors declared"
                    body={
                        <>
                            Declare what a workflow’s runs should do with <Mono>Spinto::new().expect(…)</Mono> in the application’s service providers. Each
                            behavior is then checked against every run’s journal, here and on the run’s page.
                        </>
                    }
                />
            ) : (
                <div className="space-y-12">
                    {workflows.value.map((results) => (
                        <WorkflowResults key={results.workflow} results={results} base={base} window={window} />
                    ))}
                </div>
            )}
        </>
    );
}
