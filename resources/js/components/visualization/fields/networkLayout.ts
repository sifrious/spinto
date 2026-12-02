import type { Tone } from '../../../contracts/spinto';
import type { EvidenceClass } from '../core/evidence';
import { type Point, type Rect, route, textWidth } from '../core/geometry';
import { type Issue, duplicateIds, overLimit, unknownEndpoints } from '../core/validate';

/**
 * A network of named things and the relationships between them: a workflow's observed shape, a comparison of two
 * runs, the parts of an installation. Pure: the same input always gives the same picture, so a node keeps its place
 * when a live page refreshes and an exported image matches the page it came from.
 */

export interface NetworkNode {
    id: string;
    label: string;
    /** A second line in monospace: a count, a command, a duration. */
    note?: string;
    /** A short mark on the corner, such as `×3` for three tries. */
    badge?: string;
    tone?: Tone | 'accent';
    evidence?: EvidenceClass;
    /** Drawn dashed and hollow: a place the run hasn't reached, or something that isn't there. */
    ghost?: boolean;
    /** Set in monospace, for table names and commands. */
    code?: boolean;
    /** A fixed [column, row]. Without it the node is ranked by the longest path that reaches it. */
    at?: readonly [number, number];
}

export interface NetworkEdge {
    id?: string;
    from: string;
    to: string;
    label?: string;
    evidence?: EvidenceClass;
    tone?: Tone | 'accent';
    /** How many times this relationship was seen. Thicker lines for more, on a log scale. */
    weight?: number;
    /** Drawn faint: a path the run being looked at didn't take, such as one only the other run took in a comparison. */
    ghost?: boolean;
}

export interface NetworkGroup {
    id: string;
    label: string;
    members: string[];
}

export interface NetworkInput {
    nodes: NetworkNode[];
    edges: NetworkEdge[];
    groups?: NetworkGroup[];
    /** Which way ranks run when nodes have no fixed place. */
    direction?: 'right' | 'down';
}

export interface PlacedNetworkNode extends Rect {
    node: NetworkNode;
}

export interface PlacedNetworkEdge {
    id: string;
    edge: NetworkEdge;
    points: Point[];
    labelAt: Point | null;
}

export interface PlacedNetworkGroup extends Rect {
    group: NetworkGroup;
}

export interface NetworkLayout {
    nodes: PlacedNetworkNode[];
    edges: PlacedNetworkEdge[];
    groups: PlacedNetworkGroup[];
    width: number;
    height: number;
    /** Node ids in reading order: by rank, then by place within the rank. */
    order: string[];
    issues: Issue[];
}

export const NETWORK_LIMIT = 120;
const PADDING = 24;
const COLUMN_GAP = 64;
const ROW_GAP = 22;
const GROUP_PAD = 14;
const GROUP_LABEL = 16;

export const edgeId = (edge: NetworkEdge) => edge.id ?? `${edge.from}->${edge.to}`;

export function sizeOfNode(node: NetworkNode): { width: number; height: number } {
    const label = textWidth(node.label, node.code ? 12 : 13, node.code);
    const note = node.note ? textWidth(node.note, 11, true) : 0;

    return { width: Math.max(96, Math.ceil(Math.max(label, note) + 32)), height: node.note ? 56 : 40 };
}

/** Longest-path ranks from the nodes nothing points at. Edges that would close a loop are left out of the ranking. */
export function ranks(nodes: NetworkNode[], edges: NetworkEdge[]): Map<string, number> {
    const rank = new Map(nodes.map((node) => [node.id, 0]));
    const index = new Map(nodes.map((node, position) => [node.id, position]));
    // Only edges that point forward in input order rank anything, so a loop can't grow ranks forever.
    const forward = edges.filter((edge) => (index.get(edge.from) ?? -1) < (index.get(edge.to) ?? -1));

    for (let pass = 0; pass < nodes.length; pass++) {
        let changed = false;

        for (const edge of forward) {
            const next = (rank.get(edge.from) ?? 0) + 1;

            if (next > (rank.get(edge.to) ?? 0)) {
                rank.set(edge.to, next);
                changed = true;
            }
        }

        if (!changed) break;
    }

    return rank;
}

export function layoutNetwork(input: NetworkInput): NetworkLayout {
    const { nodes, edges, groups = [], direction = 'right' } = input;
    const ids = new Set(nodes.map((node) => node.id));
    const groupIds = new Set(groups.map((group) => group.id));
    const issues = [
        ...duplicateIds(nodes, 'nodes'),
        ...duplicateIds(groups, 'groups'),
        ...unknownEndpoints(new Set([...ids, ...groupIds]), edges, 'edges'),
        ...groups.flatMap((group, position) =>
            group.members.flatMap((member, slot) =>
                ids.has(member) ? [] : [{ code: 'VIZ_GROUP_UNKNOWN_MEMBER', path: `groups[${position}].members[${slot}]`, message: `Nothing is called ${member}.` }],
            ),
        ),
        ...overLimit(nodes.length, NETWORK_LIMIT, 'nodes', 'nodes'),
    ];

    if (issues.length > 0 || nodes.length === 0) return { nodes: [], edges: [], groups: [], width: 0, height: 0, order: [], issues };

    const rank = ranks(nodes, edges);
    const cells = new Map<string, readonly [number, number]>();
    const lanes = new Map<number, string[]>();

    for (const node of nodes) {
        if (node.at) {
            cells.set(node.id, node.at);
            continue;
        }

        const r = rank.get(node.id) ?? 0;
        lanes.set(r, [...(lanes.get(r) ?? []), node.id]);
    }

    for (const [r, members] of lanes) {
        members.forEach((id, lane) => cells.set(id, direction === 'down' ? [lane, r] : [r, lane]));
    }

    const sizes = new Map(nodes.map((node) => [node.id, sizeOfNode(node)]));
    const columns = Math.max(...[...cells.values()].map(([column]) => column)) + 1;
    const rows = Math.max(...[...cells.values()].map(([, row]) => row)) + 1;
    const columnWidth = Array.from({ length: columns }, (_, column) =>
        Math.max(0, ...nodes.filter((node) => Math.floor(cells.get(node.id)![0]) === column).map((node) => sizes.get(node.id)!.width)),
    );
    const rowHeight = Array.from({ length: rows }, (_, row) =>
        Math.max(40, ...nodes.filter((node) => Math.floor(cells.get(node.id)![1]) === row).map((node) => sizes.get(node.id)!.height)),
    );
    const grouped = groups.length > 0 ? GROUP_PAD + GROUP_LABEL : 0;
    const columnX = prefix(columnWidth, COLUMN_GAP + grouped, PADDING + grouped);
    const rowY = prefix(rowHeight, ROW_GAP + grouped, PADDING + grouped);
    const columnsPerRow = new Map<number, number>();
    const rowsPerColumn = new Map<number, number>();

    for (const [column, row] of cells.values()) {
        rowsPerColumn.set(column, Math.max(rowsPerColumn.get(column) ?? 0, row + 1));
        columnsPerRow.set(row, Math.max(columnsPerRow.get(row) ?? 0, column + 1));
    }

    const fullHeight = rowY[rows]! - ROW_GAP - grouped;
    const fullWidth = columnX[columns]! - COLUMN_GAP - grouped;
    const placed: PlacedNetworkNode[] = nodes.map((node) => {
        const [column, row] = cells.get(node.id)!;
        const { width, height } = sizes.get(node.id)!;
        let cx = interpolate(columnX, columnWidth, column, COLUMN_GAP + grouped);
        let cy = interpolate(rowY, rowHeight, row, ROW_GAP + grouped);

        // A rank with fewer members than the widest sits in the middle, so parallel entries fan out and back in.
        if (!node.at && direction === 'right') cy += (fullHeight - (rowY[rowsPerColumn.get(column)!]! - ROW_GAP - grouped)) / 2;
        if (!node.at && direction === 'down') cx += (fullWidth - (columnX[columnsPerRow.get(row)!]! - COLUMN_GAP - grouped)) / 2;

        return { node, x: cx - width / 2, y: cy - height / 2, width, height };
    });

    const rects = new Map<string, Rect>(placed.map((entry) => [entry.node.id, entry]));
    const placedGroups: PlacedNetworkGroup[] = groups.map((group) => {
        const members = group.members.map((member) => rects.get(member)!);
        const x = Math.min(...members.map((member) => member.x)) - GROUP_PAD;
        const y = Math.min(...members.map((member) => member.y)) - GROUP_PAD - GROUP_LABEL;
        const right = Math.max(...members.map((member) => member.x + member.width)) + GROUP_PAD;
        const bottom = Math.max(...members.map((member) => member.y + member.height)) + GROUP_PAD;

        return { group, x, y, width: right - x, height: bottom - y };
    });

    for (const group of placedGroups) rects.set(group.group.id, group);

    const placedEdges: PlacedNetworkEdge[] = edges.map((edge) => {
        const points = route(rects.get(edge.from)!, rects.get(edge.to)!);

        return { id: edgeId(edge), edge, points, labelAt: edge.label ? longestMidpoint(points) : null };
    });

    const order = [...placed]
        .sort((a, b) => {
            const [ac, ar] = cells.get(a.node.id)!;
            const [bc, br] = cells.get(b.node.id)!;

            return direction === 'down' ? ar - br || ac - bc : ac - bc || ar - br;
        })
        .map((entry) => entry.node.id);

    const all = [...placed, ...placedGroups];
    const width = Math.max(...all.map((rect) => rect.x + rect.width)) + PADDING;
    const height = Math.max(...all.map((rect) => rect.y + rect.height)) + PADDING;

    return { nodes: placed, edges: placedEdges, groups: placedGroups, width: Math.ceil(width), height: Math.ceil(height), order, issues: [] };
}

function prefix(sizes: number[], gap: number, start: number): number[] {
    const out = [start];

    for (const size of sizes) out.push(out[out.length - 1]! + size + gap);

    return out;
}

/** The centre of a cell, allowing fractional cells for hand-placed figures. */
function interpolate(starts: number[], sizes: number[], cell: number, gap: number): number {
    const whole = Math.floor(cell);
    const start = starts[whole] ?? 0;
    const size = sizes[whole] ?? 0;

    return start + size / 2 + (cell - whole) * (size + gap);
}

function longestMidpoint(points: Point[]): Point {
    let best: Point = points[0]!;
    let longest = -1;

    for (let index = 1; index < points.length; index++) {
        const [x1, y1] = points[index - 1]!;
        const [x2, y2] = points[index]!;
        const length = Math.hypot(x2 - x1, y2 - y1);

        if (length > longest) {
            longest = length;
            best = [(x1 + x2) / 2, (y1 + y2) / 2];
        }
    }

    return best;
}
