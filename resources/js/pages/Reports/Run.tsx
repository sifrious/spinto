import { Text } from '@fluxui-dev/react';
import { usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';
import type { Entry, Known, Report, RunDetail, SharedProps, Table } from '../../contracts/spinto';
import { EntryName } from '../../components/admin';
import { ReportDocument, ReportSection, ReportTable } from '../../components/export/ReportDocument';
import { ReportLayout } from '../../components/export/ReportLayout';
import { PAYLOADS } from '../../components/export/sections';
import { StatusBadge, toneFor } from '../../components/ui';
import { GraphList } from '../../components/visualization/GraphList';
import { ImageMenu } from '../../components/visualization/export/ImageMenu';
import { attemptTreeChart, attemptTreeSvg, chartPages, timelineChart, timelineSvg } from '../../components/visualization/export/ganttSvg';
import { graphDescription, graphFits, graphSvg } from '../../components/visualization/export/graphSvg';
import { svgDataUrl } from '../../components/visualization/export/svg';
import { RunHeader } from '../../components/workflows/RunHeader';
import { PayloadInspector } from '../../components/workflows/inspector/PayloadInspector';
import { RunInspector } from '../../components/workflows/inspector/RunInspector';
import { entryState } from '../../components/workflows/status';

/** The width of a Letter page inside its margins, in CSS pixels: 8.5in less 0.6in on each side. */
const PAGE_WIDTH = 700;

/** The props `src/dashboard/handlers/exports.rs` renders for one run. */
export type RunReportProps = { report: Report };

/**
 * One run on paper (SPEC R80, R82, R83): the run's header, its execution graph, timeline and attempt tree as the
 * images the run page exports, its journal, and the inspector's details: payloads (when the export includes them),
 * the error, context names, waits and checks.
 */
export default function RunReport({ report }: RunReportProps) {
    const base = usePage<SharedProps>().props.spinto?.path ?? '/spinto';
    const { records } = report;
    const detail = asDetail(report);

    if (!detail)
        return (
            <ReportDocument report={report} back={{ href: `${base}/runs`, label: 'All runs' }}>
                {null}
            </ReportDocument>
        );

    const { run } = detail;
    const readAt = report.readAt;
    const now = Date.parse(readAt);
    const subject = run.id;
    const runTone = toneFor(run.status);
    const heading = { title: `${run.workflow} run`, subtitle: run.id };
    const timeline = timelineChart(detail, now, heading);
    const attempts = records.attemptTree ? attemptTreeChart(records.attemptTree, readAt, heading) : null;

    return (
        <ReportDocument
            report={report}
            back={{
                href: `${base}/runs/${encodeURIComponent(run.id)}`,
                label: 'Back to the run',
            }}
        >
            <RunHeader detail={detail} runsHref={`${base}/runs`} connection={null} onInspect={() => {}} />

            {records.graph && (
                <ReportSection
                    id="graph"
                    title="Execution graph"
                    description="What ran, in the order the store recorded it. Entries stacked in one column overlapped in time."
                    aside={
                        <ImageMenu
                            what="graph"
                            label="execution graph"
                            subject={subject}
                            readAt={readAt}
                            svg={() =>
                                graphSvg(detail.graph, detail.entries, runTone, {
                                    ...heading,
                                    title: `${heading.title}: execution graph`,
                                })
                            }
                        />
                    }
                >
                    {graphFits(detail.graph, PAGE_WIDTH) ? (
                        <Figure>
                            <img
                                src={svgDataUrl(graphSvg(detail.graph, detail.entries, runTone))}
                                alt={graphDescription(detail.graph, detail.entries)}
                                className="h-auto max-w-full"
                                data-image="graph"
                            />
                        </Figure>
                    ) : (
                        <>
                            <Text size="sm" className="text-zinc-600" data-graph-list>
                                The graph is wider than a Letter page, so the report lists its entries in the order the store recorded them. Its image is in the menu above.
                            </Text>
                            <GraphList graph={detail.graph} entries={detail.entries} selected={null} onSelect={() => {}} />
                        </>
                    )}
                </ReportSection>
            )}

            {records.timeline && (
                <ReportSection
                    id="timeline"
                    title="Timeline"
                    description="Every entry on one time axis from when the run was created. Solid is work, light is waiting, dashed is scheduled, dotted is a stretch with nothing recorded."
                    aside={
                        <ImageMenu
                            what="timeline"
                            label="timeline"
                            subject={subject}
                            readAt={readAt}
                            svg={() =>
                                timelineSvg(detail, now, {
                                    ...heading,
                                    title: `${heading.title}: timeline`,
                                })
                            }
                        />
                    }
                >
                    <Images pages={chartPages(timeline)} alt={timeline.description} what="timeline" />
                </ReportSection>
            )}

            {records.entries && report.sections.some((section) => section.key === 'entries') && (
                <ReportSection id="entries" title="Journal" description="Each entry the runtime recorded, in the order the run reached it.">
                    <ReportTable
                        table={journal(base, run.id)}
                        rows={detail.entries}
                        caption="Journal entries, in order"
                        cells={journalCells}
                        empty="The run has recorded no entries yet."
                    />
                </ReportSection>
            )}

            {records.attemptTree && attempts && (
                <ReportSection
                    id="attempts"
                    title="Attempt tree"
                    description="Each job attempt that advanced the run, the advances it ran, and the step tries each advance ran, as Spinto observed them."
                    aside={
                        <ImageMenu
                            what="attempts"
                            label="attempt tree"
                            subject={subject}
                            readAt={readAt}
                            svg={() =>
                                attemptTreeSvg(records.attemptTree!, readAt, {
                                    ...heading,
                                    title: `${heading.title}: attempt tree`,
                                })
                            }
                        />
                    }
                >
                    <Images pages={chartPages(attempts)} alt={attempts.description} what="attempts" />
                    {records.attemptTree.gaps.length > 0 && (
                        <ul className="list-disc space-y-1 ps-5 text-sm text-zinc-600">
                            {records.attemptTree.gaps.map((gap) => (
                                <li key={gap}>{gap}</li>
                            ))}
                        </ul>
                    )}
                </ReportSection>
            )}

            <ReportSection
                id="details"
                title="Run details"
                description="The run’s input and output, its error, the names of its context values, its waits and where each record came from."
            >
                <div className="rounded-xl border border-zinc-200 p-5">
                    <RunInspector detail={detail} now={now} />
                </div>
            </ReportSection>

            {report.sections.some((section) => section.key === PAYLOADS) && (
                <ReportSection id="payloads" title="Entry outputs" description="What each entry returned, after the payload policy.">
                    <EntryOutputs entries={detail.entries} />
                </ReportSection>
            )}
        </ReportDocument>
    );
}

RunReport.layout = ReportLayout;

/** The run as the run page gets it, from the report's records: what the export left out reads as left out. */
function asDetail(report: Report): RunDetail | null {
    const { records } = report;

    if (!records.run) return null;

    const omitted = report.omitted.find((section) => section.key === PAYLOADS)?.reason;
    const leftOut: Known<never> = {
        state: 'redacted',
        reason: omitted ? `Left out of this export. ${omitted}` : 'Left out of this export.',
    };

    return {
        run: records.run,
        input: records.input ?? leftOut,
        output: records.output ?? leftOut,
        error: records.error ?? { state: 'none' },
        contextKeys: records.contextKeys ?? { state: 'none' },
        entries: records.entries ?? [],
        waits: records.waits ?? [],
        timeline: records.timeline ?? [],
        graph: records.graph ?? {
            nodes: [],
            edges: [],
            frontier: { kind: 'finished', label: '' },
        },
        evidence: records.evidence ?? [],
    };
}

function Figure({ children }: { children: ReactNode }) {
    return <figure className="break-inside-avoid">{children}</figure>;
}

/** A chart's images, one per page of rows, each kept whole on paper. */
function Images({ pages, alt, what }: { pages: string[]; alt: string; what: string }) {
    return (
        <div className="space-y-3">
            {pages.map((svg, index) => (
                <Figure key={index}>
                    <img src={svgDataUrl(svg)} alt={pages.length > 1 ? `${alt} Part ${index + 1} of ${pages.length}.` : alt} className="h-auto w-full" data-image={what} />
                </Figure>
            ))}
        </div>
    );
}

/** The journal as a table: each entry with its status, tries, start, duration and error, linking to it on the run page. */
function journal(base: string, runId: string): Table {
    return {
        resource: 'entries',
        recordKey: 'id',
        recordUrl: `${base}/runs/${encodeURIComponent(runId)}?entry={key}`,
        filters: [],
        emptyState: { heading: 'The run has recorded no entries yet.', body: '' },
        columns: [
            { key: 'name', label: 'Entry', kind: 'text', hiddenBelow: null },
            { key: 'status', label: 'Status', kind: 'status', hiddenBelow: null },
            { key: 'tries', label: 'Tries', kind: 'count', hiddenBelow: null },
            {
                key: 'startedAt',
                label: 'Started',
                kind: 'timestamp',
                hiddenBelow: null,
            },
            {
                key: 'durationMs',
                label: 'Duration',
                kind: 'duration',
                hiddenBelow: null,
            },
            { key: 'error', label: 'Error', kind: 'error', hiddenBelow: null },
        ],
    };
}

const journalCells: Partial<Record<string, (entry: Entry) => ReactNode>> = {
    name: (entry) => <EntryName entry={entry} />,
    status: (entry) => <StatusBadge status={entryState(entry)} raw={entry.statusRaw} />,
    tries: (entry) => (entry.kind === 'step' ? <span className="tabular-nums">{entry.tries}</span> : <span className="text-zinc-400">—</span>),
};

/** Each entry's output after the payload policy, for an export that includes payloads. */
function EntryOutputs({ entries }: { entries: Entry[] }) {
    const shown = entries.filter((entry) => entry.output.state !== 'none');

    if (shown.length === 0) return <Text size="sm">No entry recorded an output.</Text>;

    return (
        <div className="space-y-6">
            {shown.map((entry) => (
                <div key={entry.id} className="break-inside-avoid-page rounded-xl border border-zinc-200 p-5">
                    <PayloadInspector title={`${entry.name} output`} payload={entry.output} />
                </div>
            ))}
        </div>
    );
}
