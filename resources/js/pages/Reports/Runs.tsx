import { usePage } from '@inertiajs/react';
import type { Report, SharedProps, Table } from '../../contracts/spinto';
import { MoreRows, ReportDocument, ReportSection, ReportTable, backQuery } from '../../components/export/ReportDocument';
import { ReportLayout } from '../../components/export/ReportLayout';
import { Meta, StatusCounts } from '../../components/ui';
import { WaitingFor } from '../Waiting/Index';

/** The props `src/dashboard/handlers/exports.rs` renders for a list of runs. */
export type RunsReportProps = { report: Report; tables: { runs: Table } };

const pages: Record<string, { path: string; noun: string; description: string }> = {
    runs: {
        path: '/runs',
        noun: 'runs',
        description: 'Every run that matched the filters, newest first.',
    },
    failures: {
        path: '/failures',
        noun: 'failed runs',
        description: 'Runs that failed, or that have a step that failed for good, newest first, with the first line of the error the runtime stored.',
    },
    waiting: {
        path: '/waiting',
        noun: 'waiting runs',
        description: 'Runs waiting for a wake, a resume or a retry, newest first.',
    },
};

const number = new Intl.NumberFormat('en');

/** The Runs, Failures or Waiting list on paper (SPEC R80, R83): counts of what it holds, then the runs, in the page's table. */
export default function RunsReport({ report, tables }: RunsReportProps) {
    const base = usePage<SharedProps>().props.spinto?.path ?? '/spinto';
    const page = pages[report.kind] ?? pages.runs!;
    const { summary, runs } = report.records;

    return (
        <ReportDocument
            report={report}
            back={{
                href: `${base}${page.path}${backQuery(report)}`,
                label: `Back to ${report.title.toLowerCase()}`,
            }}
        >
            {summary && (
                <ReportSection id="summary" title="Summary" description={`Counted from the ${page.noun} this report holds, not from the whole store.`}>
                    {/* The counts and the workflows side by side, where the page is wide enough, so the list starts on the first page. */}
                    <div className="flex flex-wrap items-start gap-x-16 gap-y-5">
                        <dl className="grid grid-cols-[auto_minmax(0,1fr)] items-start gap-x-10 gap-y-5 text-sm">
                            <Meta label="Runs">
                                <span className="text-2xl font-semibold tabular-nums">{number.format(summary.runs)}</span>
                            </Meta>
                            <Meta label="By status">
                                <StatusCounts counts={summary.byStatus} />
                            </Meta>
                        </dl>
                        {Object.keys(summary.byWorkflow).length > 0 && (
                            <table className="max-w-md min-w-64 flex-1 text-sm" data-by-workflow>
                                <caption className="sr-only">Runs by workflow</caption>
                                <thead>
                                    <tr className="border-b border-zinc-200 text-left text-xs text-zinc-500">
                                        <th scope="col" className="py-1.5 font-medium">
                                            Workflow
                                        </th>
                                        <th scope="col" className="py-1.5 text-right font-medium">
                                            Runs
                                        </th>
                                    </tr>
                                </thead>
                                <tbody>
                                    {Object.entries(summary.byWorkflow)
                                        .sort(([a, x], [b, y]) => y - x || a.localeCompare(b))
                                        .map(([workflow, count]) => (
                                            <tr key={workflow} className="border-b border-zinc-100">
                                                <td className="py-1.5 font-mono text-[13px] text-zinc-900">{workflow}</td>
                                                <td className="py-1.5 text-right tabular-nums">{number.format(count)}</td>
                                            </tr>
                                        ))}
                                </tbody>
                            </table>
                        )}
                    </div>
                </ReportSection>
            )}

            {runs && (
                <ReportSection id="runs" title={report.title} description={page.description}>
                    <ReportTable
                        table={tables.runs}
                        rows={runs.items}
                        caption={`${report.title}, newest first`}
                        cells={report.kind === 'waiting' ? { waitingFor: (run) => <WaitingFor run={run} /> } : undefined}
                        empty={`No ${page.noun} match these filters.`}
                    />
                    <MoreRows page={runs} noun={page.noun} />
                </ReportSection>
            )}
        </ReportDocument>
    );
}

RunsReport.layout = ReportLayout;
