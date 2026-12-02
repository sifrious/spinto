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

/**
 * Which way the graph reads: `across`, left to right, as the page draws it; or `down`, top to bottom, the same entries
 * with the axes swapped, for a sheet of paper narrower than the run is long. Either way, entries that overlapped in
 * time sit side by side across the flow.
 */
export type GraphDirection = 'across' | 'down';

export interface LayoutOptions {
    /** How tall every entry's card is, for an exported image whose labels wrap onto more lines. */
    nodeHeight?: number;
    direction?: GraphDirection;
}

export function layoutGraph(graph: ExecutionGraph, { nodeHeight = NODE_HEIGHT, direction = 'across' }: LayoutOptions = {}): GraphLayout {
    if (graph.nodes.length === 0) return { nodes: [], edges: [], width: 0, height: 0 };

    const down = direction === 'down';
    // A card's extent along the flow and across the lanes: its width and height across the page, the other way down it.
    const along = (size: { width: number; height: number }) => (down ? size.height : size.width);
    const across = (size: { width: number; height: number }) => (down ? size.width : size.height);
    const card = { width: NODE_WIDTH, height: nodeHeight };
    const columns = new Map<number, GraphNode[]>();

    for (const node of graph.nodes) {
        columns.set(node.column, [...(columns.get(node.column) ?? []), node]);
    }

    const order = [...columns.keys()].sort((a, b) => a - b);
    const lanesIn = (column: number) => Math.max(...(columns.get(column) ?? []).map((node) => node.lane)) + 1;
    const maxLanes = Math.max(...order.map(lanesIn));
    const slot = across(card) + LANE_GAP;
    const breadth = PADDING * 2 + maxLanes * across(card) + (maxLanes - 1) * LANE_GAP;

    const placed: PlacedNode[] = [];
    let at = PADDING;

    for (const column of order) {
        const nodes = columns.get(column) ?? [];
        const length = Math.max(...nodes.map((node) => along(sizeOf(node, nodeHeight))));
        // A column with fewer lanes than the widest sits in the middle, so parallel entries fan out and back in.
        const offset = ((maxLanes - lanesIn(column)) * slot) / 2;

        for (const node of nodes) {
            const size = sizeOf(node, nodeHeight);
            const flow = at + (length - along(size)) / 2;
            const lane = PADDING + offset + node.lane * slot + (across(card) - across(size)) / 2;

            placed.push({ node, x: down ? lane : flow, y: down ? flow : lane, ...size });
        }

        at += length + COLUMN_GAP;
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
            path: down ? downward(from, to) : connector(from, to),
            dashed: to.node.kind === 'frontier',
        });
    }

    const extent = at - COLUMN_GAP + PADDING;

    return { nodes: placed, edges, width: down ? breadth : extent, height: down ? extent : breadth };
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

/** The same connector top to bottom: from the bottom edge of one node to the top edge of the next. */
function downward(from: PlacedNode, to: PlacedNode): string {
    const x1 = from.x + from.width / 2;
    const y1 = from.y + from.height;
    const x2 = to.x + to.width / 2;
    const y2 = to.y;
    const bend = Math.max(12, (y2 - y1) / 2);

    return `M ${x1} ${y1} C ${x1} ${y1 + bend}, ${x2} ${y2 - bend}, ${x2} ${y2}`;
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
