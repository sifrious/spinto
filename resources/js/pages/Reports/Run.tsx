import { Text } from '../../kit';
import { usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';
import type { Entry, Known, Report, RunDetail, SharedProps, Table } from '../../contracts/spinto';
import { EntryName } from '../../components/admin';
import { ReportDocument, ReportSection, ReportTable } from '../../components/export/ReportDocument';
import { ReportLayout } from '../../components/export/ReportLayout';
import { PAYLOADS } from '../../components/export/sections';
import { LEFT_OUT, StatusBadge, cn } from '../../components/ui';
import { GraphList } from '../../components/visualization/GraphList';
import { ImageMenu } from '../../components/visualization/export/ImageMenu';
import { graphFits } from '../../components/visualization/export/graphSvg';
import { type Image, attemptTreeImage, attemptTreePages, graphImage, graphPages, imageUrl, timelineImage, timelinePages } from '../../components/visualization/export/images';
import { LIGHT_CSS } from '../../components/visualization/export/standalone';
import { RunHeader } from '../../components/workflows/RunHeader';
import { PayloadInspector } from '../../components/workflows/inspector/PayloadInspector';
import { RunInspector } from '../../components/workflows/inspector/RunInspector';
import { entryState, unreadJournal } from '../../components/workflows/status';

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
    const unread = unreadJournal(detail);
    // Each section can be the only one in the report, so each says what it can't show.
    const of = (description: string) => (unread ? `${description} Not the whole run: ${unread}` : description);
    const now = Date.parse(report.readAt);
    const tree = records.attemptTree;
    const timeline = timelinePages(detail, now);
    const attempts = tree ? attemptTreePages(tree, run) : [];
    // Top to bottom, the graph fits the page's width unless the run ran many entries side by side.
    const graph = records.graph && graphFits(detail.graph, PAGE_WIDTH, 'down') ? graphPages(detail) : [];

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
                    description={of('What ran, top to bottom in the order the store recorded it. Entries side by side overlapped in time.')}
                    aside={<ImageMenu what="graph" label="execution graph" image={() => graphImage(detail)} down={() => graphImage(detail, 'down')} />}
                    lead={
                        graph.length > 0 ? (
                            <ImageFigure image={graph[0]!} what="graph" />
                        ) : (
                            <Text size="sm" className="text-zinc-600" data-graph-list>
                                The graph is wider than a Letter page even top to bottom, so the report lists its entries in the order the store recorded them. The run page offers
                                the graph as an SVG or PNG image.
                            </Text>
                        )
                    }
                >
                    {graph.length > 0 ? (
                        <Images images={graph.slice(1)} what="graph" />
                    ) : (
                        <GraphList graph={detail.graph} entries={detail.entries} selected={null} onSelect={() => {}} />
                    )}
                </ReportSection>
            )}

            {records.timeline && (
                <ReportSection
                    id="timeline"
                    title="Timeline"
                    description={of(
                        `Every entry ${unread ? 'Spinto read ' : ''}on one time axis from when the run was created. Solid is work, light is waiting, dashed is scheduled${unread ? '.' : ', dotted is a stretch with nothing recorded.'}`,
                    )}
                    aside={<ImageMenu what="timeline" label="timeline" image={() => timelineImage(detail, now)} />}
                    lead={<ImageFigure image={timeline[0]!} what="timeline" />}
                >
                    <Images images={timeline.slice(1)} what="timeline" />
                </ReportSection>
            )}

            {records.entries && report.sections.some((section) => section.key === 'entries') && (
                <ReportSection id="entries" title="Journal" description={of(`Each entry ${unread ? 'Spinto read' : 'the runtime recorded'}, in the order the run reached it.`)}>
                    <ReportTable
                        table={journal(base, run.id)}
                        rows={detail.entries}
                        caption="Journal entries, in order"
                        cells={journalCells}
                        empty="The run has recorded no entries yet."
                    />
                </ReportSection>
            )}

            {tree && (
                <ReportSection
                    id="attempts"
                    title="Attempt tree"
                    description={of('Each job attempt that advanced the run, the advances it ran, and the step tries each advance ran, as Spinto observed them.')}
                    aside={<ImageMenu what="attempts" label="attempt tree" image={() => attemptTreeImage(tree, run)} />}
                    lead={<ImageFigure image={attempts[0]!} what="attempts" />}
                >
                    <Images images={attempts.slice(1)} what="attempts" />
                    {tree.gaps.length > 0 && (
                        <ul className="list-disc space-y-1 ps-5 text-sm text-zinc-600">
                            {tree.gaps.map((gap) => (
                                <li key={gap}>{gap}</li>
                            ))}
                        </ul>
                    )}
                </ReportSection>
            )}

            <ReportSection
                id="details"
                title="Run details"
                description={of('The run’s input and output, its error, the names of its context values, its waits and where each record came from.')}
            >
                <div className="rounded-xl border border-zinc-200 p-5">
                    <RunInspector detail={detail} now={now} />
                </div>
            </ReportSection>

            {report.sections.some((section) => section.key === PAYLOADS) && (
                <ReportSection id="payloads" title="Entry outputs" description={of('What each entry returned, after the payload policy.')}>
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

    if (!records.run || !records.facts) return null;

    const omitted = report.omitted.find((section) => section.key === PAYLOADS)?.reason;
    const leftOut: Known<never> = {
        state: 'redacted',
        reason: omitted ? `${LEFT_OUT}. ${omitted}` : `${LEFT_OUT}.`,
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
        facts: records.facts,
    };
}

/** One image of a visualization, kept whole on paper and always light, as the report is. */
function ImageFigure({ image, what }: { image: Image; what: string }) {
    return (
        <figure className="break-inside-avoid">
            {/* The graph, top to bottom, is narrower than the page: it sits in the middle. */}
            <img
                src={imageUrl(image, LIGHT_CSS)}
                alt={image.meta.description}
                width={image.width}
                className={cn('h-auto max-w-full', what === 'graph' && 'mx-auto')}
                data-image={what}
            />
        </figure>
    );
}

/** The rest of a chart's images, one per page of rows: each starts a page, so a part never reads as a chart of its own. */
function Images({ images, what }: { images: Image[]; what: string }) {
    return images.length === 0 ? null : (
        <div className="space-y-3">
            {images.map((image, index) => (
                <div key={index} className="print:break-before-page">
                    <ImageFigure image={image} what={what} />
                </div>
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
