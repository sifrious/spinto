import { describe, expect, it } from 'vitest';
import type { ExecutionGraph, GraphNode } from '../../../contracts/spinto';
import { readAt, tree } from '../../traces/testing';
import { completedRun, failedRun, waitingRun } from '../../workflows/testing/fixtures';
import { attemptTreeSvg, chartPages, timelineChart, timelineSvg } from './ganttSvg';
import { graphDescription, graphFits, graphSvg, graphWidth } from './graphSvg';
import { imageName, svgSize } from './image';
import { escapeXml, fit, svgDataUrl } from './svg';

/** The image as an XML document, failing the test when it isn't one. */
function parse(svg: string): Document {
    const document = new DOMParser().parseFromString(svg, 'image/svg+xml');

    expect(document.querySelector('parsererror'), svg.slice(0, 200)).toBeNull();
    expect(document.documentElement.tagName).toBe('svg');

    return document;
}

/** Presentation attributes only: the pages' content security policy refuses inline styles, and a file has no stylesheet. */
function expectStandalone(svg: string) {
    const document = parse(svg);

    expect(document.querySelectorAll('[style], [class], style, script, foreignObject, image')).toHaveLength(0);
    expect(document.documentElement.getAttribute('xmlns')).toBe('http://www.w3.org/2000/svg');
    expect(document.documentElement.getAttribute('role')).toBe('img');
    expect(document.querySelector('title')?.textContent).toBeTruthy();
    // Every colour is one of the design tokens, written as hex.
    for (const colour of svg.matchAll(/(?:fill|stroke)="([^"]+)"/g)) {
        expect(colour[1]).toMatch(/^(#[0-9a-f]{6}|none|url\(#[\w-]+\))$/);
    }

    return document;
}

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
    it('draws every node of the run from the page’s layout, as a standalone SVG', () => {
        const detail = completedRun();
        const svg = graphSvg(detail.graph, detail.entries, 'success', { title: 'customers.onboard run: execution graph', subtitle: detail.run.id });
        const document = expectStandalone(svg);
        const text = [...document.querySelectorAll('text')].map((node) => node.textContent).join(' | ');

        expect(svgSize(svg).width).toBe(graphWidth(detail.graph));
        expect(text).toContain('customers.onboard run: execution graph');
        expect(text).toContain('validate customer');
        expect(text).toContain('send welcome email');
        expect(text).toContain('Completed');
        // One connector per edge, each ending in the arrowhead.
        expect(document.querySelectorAll('path[marker-end]')).toHaveLength(detail.graph.edges.length);
        expect(document.querySelector('desc')?.textContent).toBe(graphDescription(detail.graph, detail.entries));
    });

    it('is the same image for the same run', () => {
        const detail = failedRun();

        expect(graphSvg(detail.graph, detail.entries, 'danger')).toBe(graphSvg(detail.graph, detail.entries, 'danger'));
    });

    it('escapes what the store holds and shortens what doesn’t fit', () => {
        const graph = wideGraph(1);
        graph.nodes[0]!.label = '<script>alert("x")</script> & a very long step name that cannot fit';
        const svg = graphSvg(graph, [], 'neutral');

        expectStandalone(svg);
        expect(svg).not.toContain('<script>');
        expect(escapeXml(`<a href="x">'&'</a>`)).toBe('&lt;a href=&quot;x&quot;&gt;&apos;&amp;&apos;&lt;/a&gt;');
        expect(fit('a very long step name that cannot fit', 100, 13)).toMatch(/…$/);
        expect(fit('short', 100, 13)).toBe('short');
    });

    it('fits a Letter page until it would print too small to read', () => {
        expect(graphFits(completedRun().graph, 700)).toBe(graphWidth(completedRun().graph) * 0.62 <= 700);
        expect(graphFits(wideGraph(3), 700)).toBe(true);
        expect(graphFits(wideGraph(12), 700)).toBe(false);
    });
});

describe('timeline image', () => {
    it('puts every entry on one time axis with its status and duration', () => {
        const detail = completedRun();
        const svg = timelineSvg(detail, Date.parse(detail.run.provenance.readAt), { title: 'Timeline' });
        const text = [...expectStandalone(svg).querySelectorAll('text')].map((node) => node.textContent);

        for (const entry of detail.entries) expect(text).toContain(entry.name);
        expect(text).toContain('Run created');
        expect(text).toContain('0');
    });

    it('draws a waiting run’s open wait, and stays the same for the same read', () => {
        const detail = waitingRun();
        const now = Date.parse(detail.run.provenance.readAt);

        expectStandalone(timelineSvg(detail, now, { title: 'Timeline' }));
        expect(timelineSvg(detail, now, { title: 'Timeline' })).toBe(timelineSvg(detail, now, { title: 'Timeline' }));
    });

    it('splits a long chart into pages that each repeat the axis', () => {
        const detail = completedRun();
        const chart = timelineChart(detail, Date.parse(detail.run.provenance.readAt), { title: 'Timeline' });
        const rows = chart.rows.length;
        const pages = chartPages(chart, 4);

        expect(pages).toHaveLength(Math.ceil(rows / 4));
        for (const page of pages) {
            const document = expectStandalone(page);
            // Untitled on paper: the report titles the section.
            expect([...document.querySelectorAll('text')].some((node) => node.textContent === 'Timeline')).toBe(false);
        }
    });
});

describe('attempt tree image', () => {
    it('nests job attempts, advances and step tries', () => {
        const svg = attemptTreeSvg(tree(), readAt, { title: 'Attempt tree' });
        const text = [...expectStandalone(svg).querySelectorAll('text')].map((node) => node.textContent);

        expect(text).toContain('job attempt 1');
        expect(text).toContain('advance');
        expect(text).toContain('try 1');
    });

    it('says when Spinto observed nothing, instead of drawing an empty axis', () => {
        const svg = attemptTreeSvg(tree({ jobAttempts: [] }), readAt, { title: 'Attempt tree' });

        expect(svg).toContain('Spinto has observed no job attempts for this run.');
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
