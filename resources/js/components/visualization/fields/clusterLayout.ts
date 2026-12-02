import type { Tone } from '../../../contracts/spinto';
import type { EvidenceClass } from '../core/evidence';
import { arc, type Point, textWidth } from '../core/geometry';
import { unit } from '../core/seeded';
import { type Issue, duplicateIds, overLimit, unknownEndpoints } from '../core/validate';

/**
 * Clusters: many small things, such as runs, gathered into groups by something they share, such as their status or
 * the error they failed with. Each member is a dot; dots sit on a sunflower spiral and are joined to their nearest
 * neighbours, so a group reads as one body and its size is visible at a glance.
 *
 * A member's place depends only on its position in its cluster and its own id, never on how many members follow it,
 * so a new run joins the outside of its cluster and nothing already drawn moves.
 */

export interface ClusterMember {
    id: string;
    label: string;
}

export interface Cluster {
    id: string;
    label: string;
    /** A line under the label, such as a count or the first line of an error. */
    note?: string;
    tone?: Tone | 'accent';
    evidence?: EvidenceClass;
    /** In a stable order, oldest first, so new members are added on the outside. */
    members: ClusterMember[];
}

/** A relationship between two clusters, such as a transition the runtime permits. */
export interface ClusterBridge {
    id?: string;
    from: string;
    to: string;
    label?: string;
    evidence?: EvidenceClass;
    /** Which way it bows, so two bridges between the same clusters don't overlap. */
    bow?: number;
}

export interface ClusterInput {
    clusters: Cluster[];
    bridges?: ClusterBridge[];
    /** The widest the clusters may spread before they wrap onto another row. */
    maxWidth?: number;
}

export interface PlacedCluster {
    cluster: Cluster;
    centre: Point;
    radius: number;
    dots: Point[];
    mesh: [number, number][];
    labelY: number;
}

export interface PlacedBridge {
    id: string;
    bridge: ClusterBridge;
    points: Point[];
    labelAt: Point;
}

export interface ClusterLayout {
    clusters: PlacedCluster[];
    bridges: PlacedBridge[];
    width: number;
    height: number;
    order: string[];
    issues: Issue[];
}

export const CLUSTER_MEMBER_LIMIT = 600;
const SPACING = 9;
const DOT = 3.25;
const GOLDEN = Math.PI * (3 - Math.sqrt(5));
const GAP = 56;
const PADDING = 28;
const LABEL_SPACE = 44;

export const bridgeId = (bridge: ClusterBridge) => bridge.id ?? `${bridge.from}->${bridge.to}`;

/** Where the i-th member of a cluster sits, relative to the cluster's centre. */
export function memberOffset(index: number, id: string): Point {
    const radius = SPACING * Math.sqrt(index + 0.5);
    const angle = index * GOLDEN + (unit(id) - 0.5) * 0.35;

    return [radius * Math.cos(angle), radius * Math.sin(angle)];
}

export function radiusFor(count: number): number {
    return SPACING * Math.sqrt(Math.max(count, 1)) + DOT + 6;
}

export function layoutClusters(input: ClusterInput): ClusterLayout {
    const { clusters, bridges = [], maxWidth = 960 } = input;
    const total = clusters.reduce((sum, cluster) => sum + cluster.members.length, 0);
    const issues = [
        ...duplicateIds(clusters, 'clusters'),
        ...clusters.flatMap((cluster, position) => duplicateIds(cluster.members, `clusters[${position}].members`)),
        ...unknownEndpoints(new Set(clusters.map((cluster) => cluster.id)), bridges, 'bridges'),
        ...overLimit(total, CLUSTER_MEMBER_LIMIT, 'members', 'clusters'),
    ];

    if (issues.length > 0 || clusters.length === 0) return { clusters: [], bridges: [], width: 0, height: 0, order: [], issues };

    const rows: Cluster[][] = [[]];
    let rowWidth = PADDING;

    for (const cluster of clusters) {
        const diameter = Math.max(2 * radiusFor(cluster.members.length), labelWidth(cluster));

        if (rowWidth + diameter + PADDING > maxWidth && rows[rows.length - 1]!.length > 0) {
            rows.push([]);
            rowWidth = PADDING;
        }

        rows[rows.length - 1]!.push(cluster);
        rowWidth += diameter + GAP;
    }

    const placed: PlacedCluster[] = [];
    let top = PADDING;
    let width = 0;

    for (const row of rows) {
        const tallest = Math.max(...row.map((cluster) => radiusFor(cluster.members.length)));
        let x = PADDING;

        for (const cluster of row) {
            const radius = radiusFor(cluster.members.length);
            const span = Math.max(2 * radius, labelWidth(cluster));
            const centre: Point = [x + span / 2, top + tallest];
            const dots = cluster.members.map((member, index): Point => {
                const [dx, dy] = memberOffset(index, member.id);

                return [centre[0] + dx, centre[1] + dy];
            });

            placed.push({ cluster, centre, radius, dots, mesh: nearestNeighbours(dots, 2), labelY: top + 2 * tallest + 22 });
            x += span + GAP;
        }

        width = Math.max(width, x - GAP + PADDING);
        top += 2 * tallest + LABEL_SPACE + GAP / 2;
    }

    const byId = new Map(placed.map((entry) => [entry.cluster.id, entry]));
    const placedBridges = bridges.map((bridge, index): PlacedBridge => {
        const from = byId.get(bridge.from)!;
        const to = byId.get(bridge.to)!;
        const start = edgeToward(from, to.centre);
        const end = edgeToward(to, from.centre);
        const points = arc(start, end, bridge.bow ?? (index % 2 === 0 ? 0.18 : -0.18));

        return { id: bridgeId(bridge), bridge, points, labelAt: points[Math.floor(points.length / 2)]! };
    });

    return {
        clusters: placed,
        bridges: placedBridges,
        width: Math.ceil(width),
        height: Math.ceil(top - GAP / 2 - LABEL_SPACE + 64),
        order: placed.map((entry) => entry.cluster.id),
        issues: [],
    };
}

function labelWidth(cluster: Cluster): number {
    return Math.max(textWidth(cluster.label, 13), cluster.note ? textWidth(cluster.note, 11, true) : 0) + 8;
}

/** A point on the cluster's rim facing `target`. */
function edgeToward(cluster: PlacedCluster, target: Point): Point {
    const angle = Math.atan2(target[1] - cluster.centre[1], target[0] - cluster.centre[0]);

    return [cluster.centre[0] + (cluster.radius + 4) * Math.cos(angle), cluster.centre[1] + (cluster.radius + 4) * Math.sin(angle)];
}

/** Each dot joined to its `k` nearest neighbours, each pair once. Ties go to the lower index. */
export function nearestNeighbours(dots: Point[], k: number): [number, number][] {
    const pairs = new Set<string>();
    const out: [number, number][] = [];

    dots.forEach((dot, index) => {
        const nearest = dots
            .map((other, position) => ({ position, distance: Math.hypot(other[0] - dot[0], other[1] - dot[1]) }))
            .filter(({ position }) => position !== index)
            .sort((a, b) => a.distance - b.distance || a.position - b.position)
            .slice(0, k);

        for (const { position } of nearest) {
            const pair: [number, number] = index < position ? [index, position] : [position, index];
            const key = pair.join(':');

            if (!pairs.has(key)) {
                pairs.add(key);
                out.push(pair);
            }
        }
    });

    return out;
}
