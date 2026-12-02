import type { ExecutionGraph, GraphNode } from '../../contracts/spinto';
import { readingOrder } from '../visualization/graphLayout';

/**
 * The run page's single selection: one graph node ID (an entry ID such as `step:charge card`, or
 * `run:start`, `run:end`, `run:frontier`), shared by the graph, the timeline and the inspector.
 * These helpers are pure; `useSelection` holds the state and keeps the URL in step.
 */

export type Direction = 'left' | 'right' | 'up' | 'down' | 'first' | 'last';

export function directionForKey(key: string): Direction | null {
    switch (key) {
        case 'ArrowLeft':
            return 'left';
        case 'ArrowRight':
            return 'right';
        case 'ArrowUp':
            return 'up';
        case 'ArrowDown':
            return 'down';
        case 'Home':
            return 'first';
        case 'End':
            return 'last';
        default:
            return null;
    }
}

/**
 * The node to move to from `id` in the graph. Left and right step through columns, keeping the
 * lane when the next column has it; up and down move between entries that ran at the same time.
 */
export function graphNeighbour(graph: ExecutionGraph, id: string | null, direction: Direction): string | null {
    const order = readingOrder(graph);

    if (order.length === 0) return null;

    const current = order.find((node) => node.id === id);

    if (!current || direction === 'first') return order[0]?.id ?? null;
    if (direction === 'last') return order[order.length - 1]?.id ?? null;

    if (direction === 'up' || direction === 'down') {
        const lane = current.lane + (direction === 'down' ? 1 : -1);

        return graph.nodes.find((node) => node.column === current.column && node.lane === lane)?.id ?? current.id;
    }

    const columns = [...new Set(order.map((node) => node.column))];
    const index = columns.indexOf(current.column) + (direction === 'right' ? 1 : -1);
    const column = columns[index];

    if (column === undefined) return current.id;

    const candidates = graph.nodes.filter((node) => node.column === column);

    return closestLane(candidates, current.lane)?.id ?? current.id;
}

function closestLane(nodes: GraphNode[], lane: number): GraphNode | undefined {
    return [...nodes].sort((a, b) => Math.abs(a.lane - lane) - Math.abs(b.lane - lane) || a.lane - b.lane)[0];
}

/** The ID after or before `id` in a flat list, such as the timeline's entries. Stops at the ends. */
export function listNeighbour(ids: string[], id: string | null, direction: Direction): string | null {
    if (ids.length === 0) return null;

    const index = id === null ? -1 : ids.indexOf(id);

    switch (direction) {
        case 'first':
            return ids[0] ?? null;
        case 'last':
            return ids[ids.length - 1] ?? null;
        case 'down':
        case 'right':
            return index === -1 ? (ids[0] ?? null) : (ids[Math.min(index + 1, ids.length - 1)] ?? null);
        case 'up':
        case 'left':
            return index === -1 ? (ids[0] ?? null) : (ids[Math.max(index - 1, 0)] ?? null);
    }
}

/**
 * The current URL with `?entry=` set to `id`, or removed for `null`. Other query parameters stay.
 * Colons stay readable (`entry=step:charge%20card`), so a copied link shows what it points at.
 */
export function entryUrl(href: string, id: string | null): string {
    const url = new URL(href, 'http://spinto.invalid');
    const rest = [...url.searchParams.entries()].filter(([key]) => key !== 'entry');
    const parts = rest.map(([key, value]) => `${encode(key)}=${encode(value)}`);

    if (id !== null) parts.push(`entry=${encode(id)}`);

    const query = parts.length > 0 ? `?${parts.join('&')}` : '';
    const origin = /^[a-z][a-z0-9+.-]*:/i.test(href) ? url.origin : '';

    return `${origin}${url.pathname}${query}${url.hash}`;
}

function encode(value: string): string {
    return encodeURIComponent(value).replace(/%3A/gi, ':');
}

/** Whether an ID names an entry of the run, rather than the start, end or frontier marker. */
export function isEntryId(id: string | null): id is string {
    return id !== null && !id.startsWith('run:');
}

/** Which item a key press came from: the ID whose element received it, if any. */
export function keyOrigin<T>(elements: Map<string, T>, target: T): string | null {
    for (const [id, element] of elements) {
        if (element === target) return id;
    }

    return null;
}
