import { ReadErrorCallout, type Outcome } from '../components/admin';
import { capabilityGroups } from '../components/environment/capabilities';
import { ExportControl } from '../components/export/ExportControl';
import { CapabilityList } from '../components/environment/CapabilityList';
import { CloudOwned } from '../components/platform/Cloud';
import { PageHeader } from '../components/ui';
import type { Capabilities } from '../contracts/spinto';

/** The props `src/dashboard/handlers/environment.rs` renders. */
export type EnvironmentPageProps = {
    capabilities: Outcome<Capabilities>;
};

/** What this deployment lets Spinto read, and why it can't read the rest. */
export default function Environment({ capabilities }: EnvironmentPageProps) {
    return (
        <>
            <PageHeader
                title="Environment"
                description="What this deployment lets Spinto read, and why it can’t read the rest. Spinto works it out from the application’s configuration and the store’s tables each time this page opens."
                actions={<ExportControl kind="environment" noun="the environment" />}
            />

            {capabilities.state === 'error' ? (
                <ReadErrorCallout error={capabilities.error} />
            ) : (
                <div className="space-y-10">
                    <CloudOwned platform={capabilities.value.queues.platform} />
                    <CapabilityList groups={capabilityGroups(capabilities.value)} />
                </div>
            )}
        </>
    );
}
