import { describe, expect, it } from 'vitest';
import type { ExecutionGraph, GraphNode } from '../../../contracts/spinto';
import { readAt, tree } from '../../traces/testing';
import { completedRun, failedRun, waitingRun } from '../../workflows/testing/fixtures';
import { imageName, svgSize } from './download';
import { chartDrawing, chartPages, timelineChart } from './ganttSvg';
import { graphDescription, graphDrawing, graphFits, graphPages as graphPageDrawings, graphWidth } from './graphSvg';
import { attemptTreeImage, attemptTreePages, graphImage, graphPages, imageFile, timelineImage, timelinePages } from './images';
import { LIGHT_CSS, STANDALONE_PADDING, standaloneSvg } from './standalone';
import { escapeXml, svgDataUrl, textWidth, wrap } from './svg';

/** The markup as an XML document, failing the test when it isn't one. */
function parse(svg: string): Document {
    const document = new DOMParser().parseFromString(svg, 'image/svg+xml');

    expect(document.querySelector('parsererror'), svg.slice(0, 200)).toBeNull();
    expect(document.documentElement.tagName).toBe('svg');

    return document;
}

/**
 * A drawing uses presentation attributes only: the pages' content security policy refuses inline styles, and the
 * wrapper's stylesheet recolours it by matching those attributes.
 */
function expectDrawing(svg: string) {
    const document = parse(svg);

    expect(document.querySelectorAll('[style], [class], style, script, foreignObject, image')).toHaveLength(0);
    // Nothing is shortened: a file has no hover to show the rest.
    expect(svg).not.toContain('…');
    // Every colour is one of the design tokens, written as hex.
    for (const colour of svg.matchAll(/(?:fill|stroke)="([^"]+)"/g)) {
        expect(colour[1]).toMatch(/^(#[0-9a-f]{6}|none|url\(#[\w-]+\))$/);
    }

    return document;
}

/** A file: the drawing inside, with its title, description, provenance and one stylesheet. */
function expectFile(svg: string) {
    const document = parse(svg);

    expect(document.documentElement.getAttribute('xmlns')).toBe('http://www.w3.org/2000/svg');
    expect(document.documentElement.getAttribute('role')).toBe('img');
    expect(document.querySelector('title')?.textContent).toBeTruthy();
    expect(document.querySelector('desc')?.textContent).toBeTruthy();
    expect(JSON.parse(document.querySelector('metadata')?.textContent ?? '')).toEqual(expect.objectContaining({ view: expect.stringMatching(/^spinto\./) }));
    expect(document.querySelectorAll('style')).toHaveLength(1);
    expect(document.querySelectorAll('script, foreignObject, image, [class]')).toHaveLength(0);

    return document;
}

/** A page no graph fills. */
const huge = { width: 700, first: 100_000, height: 100_000 };

function wideGraph(columns: number): ExecutionGraph {
    const nodes: GraphNode[] = Array.from({ length: columns }, (_, column) => ({
        id: `step:${column}`,
        entryIndex: column,
        kind: 'step',
        label: `step ${column}`,
        status: 'completed',
        column,
        lane: 0,
    }));

    return {
        nodes,
        edges: nodes.slice(1).map((node, index) => ({ from: nodes[index]!.id, to: node.id, kind: 'observedSequence' })),
        frontier: { kind: 'finished', label: 'Completed' },
    };
}

describe('graph image', () => {
    it('draws every node of the run from the page’s layout, and its file says what it shows', () => {
        const detail = completedRun();
        const image = graphImage(detail);
        expectDrawing(image.markup);
        const svg = imageFile(image);
        const document = expectFile(svg);
        const text = [...document.querySelectorAll('text')].map((node) => node.textContent).join(' | ');

        expect(svgSize(svg).width).toBe(graphWidth(detail.graph));
        expect(text).toContain('customers.onboard run: execution graph');
        expect(text).toContain('validate customer');
        expect(text).toContain('send welcome email');
        expect(text).toContain('Completed');
        // One connector per edge, each ending in the arrowhead.
        expect(document.querySelectorAll('path[marker-end]')).toHaveLength(detail.graph.edges.length);
        expect(document.querySelector('desc')?.textContent).toBe(graphDescription(detail.graph, detail.entries));
        expect(JSON.parse(document.querySelector('metadata')!.textContent!)).toEqual({ view: 'spinto.graph@1', source: detail.run.id, readAt: detail.run.provenance.readAt });
    });

    it('is the same image for the same run', () => {
        const detail = failedRun();

        expect(imageFile(graphImage(detail))).toBe(imageFile(graphImage(detail)));
    });

    it('escapes what the store holds and wraps what doesn’t fit, leaving nothing out', () => {
        const graph = wideGraph(1);
        graph.nodes[0]!.label = '<script>alert("x")</script> & a very long step name that cannot fit on one line of a card';
        const svg = graphDrawing(graph, [], 'neutral');
        const text = [...parse(svg).querySelectorAll('text')].map((node) => node.textContent).join(' ');

        expectDrawing(svg);
        expect(svg).not.toContain('<script>');
        expect(text).toContain('a very long step name that cannot fit on one line of a card');
        expect(svgSize(svg).height).toBeGreaterThan(64 + 24);
        expect(escapeXml(`<a href="x">'&'</a>`)).toBe('&lt;a href=&quot;x&quot;&gt;&apos;&amp;&apos;&lt;/a&gt;');

        const id = 'database:01a23566-16cc-75f2-8bda-5af8165c1f0e';
        const lines = wrap(`Interrupted on ${id}`, 120, 12);
        expect(lines.join('').replace(/\s/g, '')).toBe(`Interruptedon${id}`);
        for (const line of lines) expect(textWidth(line, 12)).toBeLessThanOrEqual(120);
        expect(wrap(id, 200, 12)).toEqual(['database:01a23566-16cc-75f2-', '8bda-5af8165c1f0e']);
        expect(wrap('short', 100, 13)).toEqual(['short']);
    });

    it('fits a Letter page until its status words would print smaller than about 8pt', () => {
        expect(graphFits(completedRun().graph, 700)).toBe(graphWidth(completedRun().graph) * 0.85 <= 700);
        expect(graphFits(wideGraph(3), 700)).toBe(true);
        expect(graphFits(wideGraph(12), 700)).toBe(false);
        // Top to bottom, a long run fits: it is as wide as its most entries side by side.
        expect(graphFits(wideGraph(12), 700, 'down')).toBe(true);
        expect(graphFits(completedRun().graph, 700, 'down')).toBe(true);
    });

    it('prints a long graph top to bottom over pages that each take as many rows as fit', () => {
        const page = { width: 700, first: 400, height: 500 };
        // How tall each drawing prints as a file, with its padding, at the width the report gives it.
        const printed = ({ drawings, width }: ReturnType<typeof graphPageDrawings>) =>
            drawings.map((drawn) => ((svgSize(drawn).height + 2 * STANDALONE_PADDING) * width) / (svgSize(drawn).width + 2 * STANDALONE_PADDING));
        // One row more, one row taller: a chain of steps draws a row per step.
        const pitch =
            svgSize(graphPageDrawings(wideGraph(3), [], 'success', huge).drawings[0]!).height - svgSize(graphPageDrawings(wideGraph(2), [], 'success', huge).drawings[0]!).height;

        for (const steps of [6, 9, 14, 20]) {
            const graph = wideGraph(steps);
            const pages = graphPageDrawings(graph, [], 'success', page);
            const words = pages.drawings.map((drawn) => [...expectDrawing(drawn).querySelectorAll('text')].map((node) => node.textContent));
            const heights = printed(pages);

            expect(pages.drawings.length, `${steps} steps`).toBeGreaterThan(1);
            // Every entry is on exactly one page, whole.
            for (const node of graph.nodes) expect(words.filter((text) => text.includes(node.label))).toHaveLength(1);
            // Each page fits, and takes as many rows as fit, but the one that gives rows to the last.
            heights.forEach((height, index) => expect(height).toBeLessThanOrEqual(index === 0 ? page.first : page.height));
            heights.slice(0, -2).forEach((height, index) => expect(height).toBeGreaterThan((index === 0 ? page.first : page.height) - pitch));
            // The last page keeps at least three rows: its steps and the run's end.
            expect(words.at(-1)!.filter((text) => /^step \d+$/.test(text ?? '')).length + 1, `${steps} steps`).toBeGreaterThanOrEqual(3);
        }
    });

    it('prints a graph that fits one page at three quarters of its size whole', () => {
        const graph = wideGraph(14);
        const full = graphPageDrawings(graph, [], 'success', huge);
        const height = svgSize(full.drawings[0]!).height + 2 * STANDALONE_PADDING;
        const whole = graphPageDrawings(graph, [], 'success', { width: 700, first: height * 0.8, height: height * 0.8 });

        expect(whole.drawings).toEqual(full.drawings);
        // The report prints it at 80% of its size, which fits the page.
        expect(whole.width).toBe(Math.floor(full.width * 0.8));
        expect(graphPageDrawings(graph, [], 'success', { width: 700, first: height * 0.7, height: height * 0.7 }).drawings.length).toBeGreaterThan(1);
    });

    it('prints a completed run’s graph as images of the same view', () => {
        const detail = completedRun();
        const images = graphPages(detail);
        expect(images.map((image) => image.meta.view)).toEqual(images.map(() => 'spinto.graph@1'));
        expect(svgSize(graphImage(detail, 'down').markup).width).toBe(graphWidth(detail.graph, 'down') - 2 * STANDALONE_PADDING);
        expect([...parse(graphImage(detail, 'down').markup).querySelectorAll('text')].map((node) => node.textContent).join(' ')).toContain('execution graph, top to bottom');
    });
});

describe('timeline image', () => {
    it('puts every entry on one time axis with its status and duration', () => {
        const detail = completedRun();
        const image = timelineImage(detail, Date.parse(detail.run.provenance.readAt));
        expectDrawing(image.markup);
        const text = [...expectFile(imageFile(image)).querySelectorAll('text')].map((node) => node.textContent);

        for (const entry of detail.entries) expect(text).toContain(entry.name);
        expect(text).toContain('Run created');
        expect(text).toContain('0');
    });

    it('draws a waiting run’s open wait, and stays the same for the same read', () => {
        const detail = waitingRun();
        const now = Date.parse(detail.run.provenance.readAt);

        expectDrawing(timelineImage(detail, now).markup);
        expect(imageFile(timelineImage(detail, now))).toBe(imageFile(timelineImage(detail, now)));
    });

    it('splits a long chart into pages that each repeat the axis', () => {
        const detail = completedRun();
        const chart = timelineChart(detail, Date.parse(detail.run.provenance.readAt), { title: 'Timeline' });
        const rows = chart.rows.length;
        const pages = chartPages(chart, 4 * 46);

        expect(pages.length).toBeGreaterThan(1);
        for (const page of pages) {
            const document = expectDrawing(page);
            // Untitled on paper: the report titles the section.
            expect([...document.querySelectorAll('text')].some((node) => node.textContent === 'Timeline')).toBe(false);
        }
        expect(rows).toBeGreaterThan(4);

        // Rows are shared out evenly by height: 17 rows with room for 16 print as 8 and 9, not 16 and a lone row.
        const seventeen = { ...chart, rows: Array.from({ length: 17 }, (_, index) => ({ ...chart.rows[0]!, key: `row-${index}`, title: `row ${index}` })) };
        const counts = chartPages(seventeen, 16 * 46).map((page) => (page.match(/>row \d+</g) ?? []).length);
        expect(counts).toEqual([8, 9]);

        // A row whose words take more lines grows to hold them, and nothing is cut off.
        const long = {
            ...chart.rows[0]!,
            title: 'send the welcome email to every address on the account, then record that it went',
            detail: 'database:01a23566-16cc-75f2-8bda-5af8165c1f0e',
            caption: 'No outcome was observed: the worker may have stopped before it reported one, or the attempt is still running somewhere Spinto cannot see.',
        };
        const grown = chartDrawing({ ...chart, rows: [long] }, false);
        const words = [...expectDrawing(grown).querySelectorAll('text')].map((node) => node.textContent).join(' ');
        expect(svgSize(grown).height).toBeGreaterThan(28 + 46);
        for (const part of [long.title, long.caption]) expect(words).toContain(part);
        expect(words.replace(/\s/g, '')).toContain(long.detail);

        const images = timelinePages(detail, Date.parse(detail.run.provenance.readAt));
        expect(images.map((image) => image.meta.view)).toEqual(images.map(() => 'spinto.timeline@1'));
    });
});

describe('attempt tree image', () => {
    it('nests job attempts, advances and step tries', () => {
        const run = completedRun().run;
        const image = attemptTreeImage(tree(), run);
        expectDrawing(image.markup);
        const document = expectFile(imageFile(image));
        const text = [...document.querySelectorAll('text')].map((node) => node.textContent);

        expect(JSON.parse(document.querySelector('metadata')!.textContent!)).toEqual({ view: 'spinto.attempt-tree@1', source: run.id, readAt });

        expect(text).toContain('job attempt 1');
        expect(text).toContain('advance');
        expect(text).toContain('try 1');
    });

    it('says when Spinto observed nothing, instead of drawing an empty axis', () => {
        const [page] = attemptTreePages(tree({ jobAttempts: [] }), completedRun().run);

        expect(page!.markup).toContain('Spinto has observed no job attempts for this run.');
    });
});

describe('the standalone file', () => {
    const meta = { title: 'A <run>', description: 'What it shows & why', source: 'run-1', readAt: '2026-12-02T03:15:02Z', view: 'spinto.graph@1' };

    it('pads the drawing, escapes the facts and drops what only the page could act on', () => {
        const svg = standaloneSvg('<svg width="100" height="40"><rect role="button" tabindex="0" aria-pressed="true" width="10" height="10" fill="#ffffff"/></svg>', meta);
        const document = expectFile(svg);

        expect(svgSize(svg)).toEqual({ width: 100 + 2 * STANDALONE_PADDING, height: 40 + 2 * STANDALONE_PADDING });
        expect(document.querySelector('title')?.textContent).toBe('A <run>');
        expect(svg).not.toMatch(/role="button"|tabindex|aria-pressed/);
        expect(() => standaloneSvg('<g/>', meta)).toThrow();
    });

    it('follows the reader’s dark setting, unless it is for paper', () => {
        const drawing = '<svg width="10" height="10"><rect width="10" height="10" fill="#ffffff"/></svg>';

        expect(standaloneSvg(drawing, meta)).toContain('@media (prefers-color-scheme: dark)');
        expect(standaloneSvg(drawing, meta, { css: LIGHT_CSS })).not.toContain('prefers-color-scheme');
        expect(standaloneSvg(drawing, meta, { css: LIGHT_CSS })).toContain(LIGHT_CSS);
    });
});

describe('saving images', () => {
    it('names files by what they show, the run and the read time', () => {
        expect(imageName('graph', '019ae0b2-5c41-7d3a-9e11-3f7c2a8b6d10', '2026-12-02T03:15:02.120Z', 'svg')).toBe('spinto-graph-019ae0b2-20261202-031502.svg');
        expect(imageName('timeline', '../x', 'not a time', 'png')).toBe('spinto-timeline-x-undated.png');
    });

    it('embeds as a data: URL, which the pages’ image policy allows', () => {
        expect(svgDataUrl('<svg/>')).toBe('data:image/svg+xml;charset=utf-8,%3Csvg%2F%3E');
    });
});
