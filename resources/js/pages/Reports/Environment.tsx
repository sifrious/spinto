import { usePage } from '@inertiajs/react';
import type { Report, SharedProps } from '../../contracts/spinto';
import { capabilityGroups } from '../../components/environment/capabilities';
import { CapabilityList } from '../../components/environment/CapabilityList';
import { ReportDocument, ReportSection } from '../../components/export/ReportDocument';
import { ReportLayout } from '../../components/export/ReportLayout';
import { CloudOwned } from '../../components/platform/Cloud';

/** The props `src/dashboard/handlers/exports.rs` renders for the environment. */
export type EnvironmentReportProps = { report: Report };

/** What this deployment lets Spinto read, and why it can't read the rest, on paper (SPEC R80, R83). */
export default function EnvironmentReport({ report }: EnvironmentReportProps) {
    const base = usePage<SharedProps>().props.spinto?.path ?? '/spinto';
    const { capabilities } = report.records;

    return (
        <ReportDocument report={report} back={{ href: `${base}/environment`, label: 'Back to the environment' }}>
            {capabilities && (
                <ReportSection
                    id="capabilities"
                    title="Capabilities"
                    description="Worked out from the application’s configuration and the store’s tables when the report was read."
                >
                    <div className="space-y-10">
                        <CloudOwned platform={capabilities.queues.platform} />
                        <CapabilityList groups={capabilityGroups(capabilities)} />
                    </div>
                </ReportSection>
            )}
        </ReportDocument>
    );
}

EnvironmentReport.layout = ReportLayout;
