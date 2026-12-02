import type { AttemptTree, RunDetail } from '../../../contracts/spinto';
import { toneFor } from '../../ui';
import { type Chart, attemptTreeChart, chartDrawing, chartPages, timelineChart } from './ganttSvg';
import type { GraphDirection } from '../graphLayout';
import { graphDescription, graphDrawing, graphPages as graphPageDrawings } from './graphSvg';
import { type ExportMeta, standaloneSvg } from './standalone';
import { svgDataUrl } from './svg';

/*
 * The run's visualizations as images (SPEC R82): each drawing with the facts `standaloneSvg` writes into its file.
 * The run page's image menus and the printed run report both start here.
 */

/** A drawing and what its file says about it. */
export interface Image {
    markup: string;
    meta: ExportMeta;
    /** The width it prints at as a file, in CSS pixels, when the report sizes it to fit a page. */
    width?: number;
}

type Run = Pick<RunDetail['run'], 'id' | 'workflow' | 'status'>;

/** What to draw at the top of a downloaded image; a report titles its sections itself. */
const heading = (run: Run, what: string) => ({ title: `${run.workflow} run: ${what}`, subtitle: run.id });

type GraphDetail = Pick<RunDetail, 'run' | 'graph' | 'entries'>;

function graphMeta(detail: GraphDetail): ExportMeta {
    return {
        title: `${detail.run.workflow} run: execution graph`,
        description: graphDescription(detail.graph, detail.entries),
        source: detail.run.id,
        readAt: detail.run.provenance.readAt,
        view: 'spinto.graph@1',
    };
}

/** The graph as one image, left to right as the page draws it, or top to bottom. */
export function graphImage(detail: GraphDetail, direction: GraphDirection = 'across'): Image {
    const title = heading(detail.run, direction === 'down' ? 'execution graph, top to bottom' : 'execution graph');

    return { markup: graphDrawing(detail.graph, detail.entries, toneFor(detail.run.status), { title, direction }), meta: graphMeta(detail) };
}

/** The graph for paper: top to bottom, one untitled image per page of rows, each saying which part it is. */
export function graphPages(detail: GraphDetail): Image[] {
    const { drawings, width } = graphPageDrawings(detail.graph, detail.entries, toneFor(detail.run.status));
    const meta = graphMeta(detail);

    return drawings.map((markup, index) => ({
        markup,
        meta: drawings.length > 1 ? { ...meta, description: `${meta.description} Part ${index + 1} of ${drawings.length}.` } : meta,
        width,
    }));
}

function chartMeta(chart: Chart, run: Run, readAt: string, view: string): ExportMeta {
    return { title: chart.title.title, description: chart.description, source: run.id, readAt, view };
}

export function timelineImage(detail: RunDetail, now: number): Image {
    const chart = timelineChart(detail, now, heading(detail.run, 'timeline'));

    return { markup: chartDrawing(chart), meta: chartMeta(chart, detail.run, detail.run.provenance.readAt, 'spinto.timeline@1') };
}

export function attemptTreeImage(tree: AttemptTree, run: Run): Image {
    const chart = attemptTreeChart(tree, tree.provenance.readAt, heading(run, 'attempt tree'));

    return { markup: chartDrawing(chart), meta: chartMeta(chart, run, tree.provenance.readAt, 'spinto.attempt-tree@1') };
}

/** A chart for paper: one untitled image per page of rows, each saying which part it is. */
function pages(chart: Chart, run: Run, readAt: string, view: string): Image[] {
    const drawings = chartPages(chart);
    const meta = chartMeta(chart, run, readAt, view);

    return drawings.map((markup, index) => ({
        markup,
        meta: drawings.length > 1 ? { ...meta, description: `${meta.description} Part ${index + 1} of ${drawings.length}.` } : meta,
    }));
}

export function timelinePages(detail: RunDetail, now: number): Image[] {
    return pages(timelineChart(detail, now, heading(detail.run, 'timeline')), detail.run, detail.run.provenance.readAt, 'spinto.timeline@1');
}

export function attemptTreePages(tree: AttemptTree, run: Run): Image[] {
    return pages(attemptTreeChart(tree, tree.provenance.readAt, heading(run, 'attempt tree')), run, tree.provenance.readAt, 'spinto.attempt-tree@1');
}

/** The image as a file: following the reader's light or dark setting, unless `css` says otherwise. */
export function imageFile({ markup, meta }: Image, css?: string): string {
    return standaloneSvg(markup, meta, css === undefined ? {} : { css });
}

/** The image as a data: URL for an <img>, which the pages' content security policy allows. */
export function imageUrl(image: Image, css?: string): string {
    return svgDataUrl(imageFile(image, css));
}
