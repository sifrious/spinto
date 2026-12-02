import type { ExecutionGraph, GraphNode } from '../../contracts/spinto';

/**
 * Places the observed execution graph on a grid: one column per step in observed order, one lane
 * per entry that overlapped in time. Pure, so the layout is the same in tests, on the server's
 * fixtures and in the browser. Positions are in CSS pixels.
 */

export const NODE_WIDTH = 180;
export const NODE_HEIGHT = 64;
export const TERMINAL_WIDTH = 104;
export const TERMINAL_HEIGHT = 36;
export const COLUMN_GAP = 36;
export const LANE_GAP = 12;
export const PADDING = 12;

export interface PlacedNode {
    node: GraphNode;
    x: number;
    y: number;
    width: number;
    height: number;
}

export interface PlacedEdge {
    id: string;
    from: string;
    to: string;
    path: string;
    /** Edges into the frontier lead somewhere the runtime hasn't recorded yet. */
    dashed: boolean;
}

export interface GraphLayout {
    nodes: PlacedNode[];
    edges: PlacedEdge[];
    width: number;
    height: number;
}

export function isTerminal(node: GraphNode): boolean {
    return node.kind === 'start' || node.kind === 'end';
}

function sizeOf(node: GraphNode, nodeHeight: number): { width: number; height: number } {
    return isTerminal(node) ? { width: TERMINAL_WIDTH, height: TERMINAL_HEIGHT } : { width: NODE_WIDTH, height: nodeHeight };
}

/** `nodeHeight` makes every entry's card taller, for an exported image whose labels wrap onto more lines. */
export function layoutGraph(graph: ExecutionGraph, nodeHeight = NODE_HEIGHT): GraphLayout {
    if (graph.nodes.length === 0) return { nodes: [], edges: [], width: 0, height: 0 };

    const columns = new Map<number, GraphNode[]>();

    for (const node of graph.nodes) {
        columns.set(node.column, [...(columns.get(node.column) ?? []), node]);
    }

    const order = [...columns.keys()].sort((a, b) => a - b);
    const lanesIn = (column: number) => Math.max(...(columns.get(column) ?? []).map((node) => node.lane)) + 1;
    const maxLanes = Math.max(...order.map(lanesIn));
    const slot = nodeHeight + LANE_GAP;
    const height = PADDING * 2 + maxLanes * nodeHeight + (maxLanes - 1) * LANE_GAP;

    const placed: PlacedNode[] = [];
    let x = PADDING;

    for (const column of order) {
        const nodes = columns.get(column) ?? [];
        const width = Math.max(...nodes.map((node) => sizeOf(node, nodeHeight).width));
        // A column with fewer lanes than the tallest sits in the middle, so parallel entries fan out and back in.
        const offset = ((maxLanes - lanesIn(column)) * slot) / 2;

        for (const node of nodes) {
            const size = sizeOf(node, nodeHeight);
            const top = PADDING + offset + node.lane * slot + (nodeHeight - size.height) / 2;

            placed.push({ node, x: x + (width - size.width) / 2, y: top, ...size });
        }

        x += width + COLUMN_GAP;
    }

    const byId = new Map(placed.map((entry) => [entry.node.id, entry]));
    const edges: PlacedEdge[] = [];

    for (const edge of graph.edges) {
        const from = byId.get(edge.from);
        const to = byId.get(edge.to);

        if (!from || !to) continue;

        edges.push({
            id: `${edge.from}->${edge.to}`,
            from: edge.from,
            to: edge.to,
            path: connector(from, to),
            dashed: to.node.kind === 'frontier',
        });
    }

    return { nodes: placed, edges, width: x - COLUMN_GAP + PADDING, height };
}

/** A smooth connector from the right edge of one node to the left edge of the next. */
export function connector(from: PlacedNode, to: PlacedNode): string {
    const x1 = from.x + from.width;
    const y1 = from.y + from.height / 2;
    const x2 = to.x;
    const y2 = to.y + to.height / 2;
    const bend = Math.max(12, (x2 - x1) / 2);

    return `M ${x1} ${y1} C ${x1 + bend} ${y1}, ${x2 - bend} ${y2}, ${x2} ${y2}`;
}

/** Nodes in reading order: by column, then lane. */
export function readingOrder(graph: ExecutionGraph): GraphNode[] {
    return [...graph.nodes].sort((a, b) => a.column - b.column || a.lane - b.lane);
}

/** The other nodes that share a column with this one: entries that overlapped in time. */
export function siblingsOf(graph: ExecutionGraph, id: string): GraphNode[] {
    const node = graph.nodes.find((candidate) => candidate.id === id);

    if (!node) return [];

    return graph.nodes.filter((candidate) => candidate.column === node.column && candidate.id !== id);
}
