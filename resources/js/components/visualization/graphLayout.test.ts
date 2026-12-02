import { describe, expect, it } from 'vitest';
import { completedRun, waitingRun } from '../workflows/testing/fixtures';
import { COLUMN_GAP, NODE_HEIGHT, NODE_WIDTH, TERMINAL_WIDTH, layoutGraph, readingOrder, siblingsOf } from './graphLayout';

describe('layoutGraph', () => {
    it('places every node once and draws every edge', () => {
        const graph = completedRun().graph;
        const layout = layoutGraph(graph);

        expect(layout.nodes).toHaveLength(graph.nodes.length);
        expect(layout.edges).toHaveLength(graph.edges.length);
        expect(new Set(layout.nodes.map((placed) => placed.node.id)).size).toBe(graph.nodes.length);
    });

    it('stacks entries that overlapped in one column, one above the other', () => {
        const layout = layoutGraph(completedRun().graph);
        const billing = layout.nodes.find((placed) => placed.node.id === 'step:create billing profile')!;
        const subdomain = layout.nodes.find((placed) => placed.node.id === 'step:reserve subdomain')!;

        expect(billing.x).toBe(subdomain.x);
        expect(subdomain.y).toBeGreaterThanOrEqual(billing.y + NODE_HEIGHT);
    });

    it('lays the same entries out top to bottom, with entries that overlapped side by side', () => {
        const graph = completedRun().graph;
        const across = layoutGraph(graph);
        const down = layoutGraph(graph, { direction: 'down' });
        const billing = down.nodes.find((placed) => placed.node.id === 'step:create billing profile')!;
        const subdomain = down.nodes.find((placed) => placed.node.id === 'step:reserve subdomain')!;
        const account = down.nodes.find((placed) => placed.node.id === 'step:create account')!;

        expect(down.nodes.map((placed) => placed.node.id)).toEqual(across.nodes.map((placed) => placed.node.id));
        expect(down.edges).toHaveLength(across.edges.length);
        expect(billing.y).toBe(subdomain.y);
        expect(subdomain.x).toBeGreaterThanOrEqual(billing.x + NODE_WIDTH);
        expect(billing.y).toBeGreaterThanOrEqual(account.y + account.height + COLUMN_GAP);
        // Two lanes wide and as long as the run: the axes of the page's layout, swapped.
        expect(down.width).toBeLessThan(across.width);
        expect(down.height).toBeGreaterThan(across.height);
        for (const edge of down.edges) expect(edge.path).toMatch(/^M [\d.]+ [\d.]+ C /);
    });

    it('centres single-lane columns between the lanes of a parallel column', () => {
        const layout = layoutGraph(completedRun().graph);
        const account = layout.nodes.find((placed) => placed.node.id === 'step:create account')!;
        const billing = layout.nodes.find((placed) => placed.node.id === 'step:create billing profile')!;
        const subdomain = layout.nodes.find((placed) => placed.node.id === 'step:reserve subdomain')!;

        expect(account.y + account.height / 2).toBeCloseTo((billing.y + subdomain.y + subdomain.height) / 2);
    });

    it('moves left to right in observed order without overlaps', () => {
        const layout = layoutGraph(completedRun().graph);
        const lanes = layout.nodes.filter((placed) => placed.node.lane === 0).sort((a, b) => a.node.column - b.node.column);

        for (let index = 1; index < lanes.length; index++) {
            const previous = lanes[index - 1]!;

            expect(lanes[index]!.x).toBeGreaterThanOrEqual(previous.x + previous.width + COLUMN_GAP - 0.001);
        }
    });

    it('draws start and end smaller than entries', () => {
        const layout = layoutGraph(completedRun().graph);

        expect(layout.nodes.find((placed) => placed.node.kind === 'start')!.width).toBe(TERMINAL_WIDTH);
        expect(layout.nodes.find((placed) => placed.node.kind === 'step')!.width).toBe(NODE_WIDTH);
    });

    it('dashes only the edge into the frontier', () => {
        const layout = layoutGraph(waitingRun().graph);
        const dashed = layout.edges.filter((edge) => edge.dashed);

        expect(dashed).toHaveLength(1);
        expect(dashed[0]!.to).toBe('run:frontier');
    });

    it('fits the canvas around every node', () => {
        const layout = layoutGraph(completedRun().graph);

        for (const placed of layout.nodes) {
            expect(placed.x + placed.width).toBeLessThanOrEqual(layout.width);
            expect(placed.y + placed.height).toBeLessThanOrEqual(layout.height);
        }
    });

    it('skips edges to nodes it does not have, and handles an empty graph', () => {
        const graph = completedRun().graph;

        graph.edges.push({ from: 'run:start', to: 'step:nowhere', kind: 'observedSequence' });

        expect(layoutGraph(graph).edges).toHaveLength(graph.edges.length - 1);
        expect(layoutGraph({ nodes: [], edges: [], frontier: { kind: 'queued', label: 'Queued' } })).toEqual({ nodes: [], edges: [], width: 0, height: 0 });
    });
});

describe('graph helpers', () => {
    it('reads nodes by column, then lane', () => {
        const ids = readingOrder(completedRun().graph).map((node) => node.id);

        expect(ids.slice(0, 5)).toEqual(['run:start', 'step:validate customer', 'step:create account', 'step:create billing profile', 'step:reserve subdomain']);
        expect(ids[ids.length - 1]).toBe('run:end');
    });

    it('finds the entries that ran alongside one', () => {
        expect(siblingsOf(completedRun().graph, 'step:create billing profile').map((node) => node.id)).toEqual(['step:reserve subdomain']);
        expect(siblingsOf(completedRun().graph, 'step:create account')).toEqual([]);
    });
});
