import type { Entry, RunDetail } from '../../../contracts/spinto';
import type { NetworkEdge, NetworkInput, NetworkNode } from '../fields/networkLayout';
import { graphOf } from './endings';

/**
 * Two runs of one workflow, side by side as one network: entries both runs reached, entries only one of them reached,
 * and entries both reached that ended differently. Entries are matched by id, so a renamed step shows as one removed
 * and one added rather than being guessed into a match.
 */
export type DiffKind = 'same' | 'changed' | 'onlyBefore' | 'onlyAfter';

export interface RunDiff extends NetworkInput {
    kinds: Map<string, DiffKind>;
}

const describe = (entry: Entry) => `${entry.status}${entry.tries > 1 ? ` ×${entry.tries}` : ''}`;

export function runDiff(before: RunDetail, after: RunDetail): RunDiff {
    const a = new Map(before.entries.map((entry) => [entry.id, entry]));
    const b = new Map(after.entries.map((entry) => [entry.id, entry]));
    const first = graphOf(before);
    const second = graphOf(after);
    const inFirst = new Set(first.nodes.map((node) => node.id));
    const inSecond = new Set(second.nodes.map((node) => node.id));
    const order: string[] = [];
    const kinds = new Map<string, DiffKind>();

    for (const node of [...second.nodes, ...first.nodes].sort((x, y) => x.column - y.column || x.lane - y.lane)) {
        if (node.kind === 'frontier' || order.includes(node.id)) continue;
        order.push(node.id);
    }

    const labels = new Map([...first.nodes, ...second.nodes].map((node) => [node.id, node.label]));
    const nodes: NetworkNode[] = order.map((id) => {
        const was = a.get(id);
        const now = b.get(id);
        const kind: DiffKind = inFirst.has(id) && inSecond.has(id) ? (was && now && describe(was) !== describe(now) ? 'changed' : 'same') : inFirst.has(id) ? 'onlyBefore' : 'onlyAfter';

        kinds.set(id, kind);

        if (kind === 'changed') return { id, label: labels.get(id)!, note: `${describe(was!)} → ${describe(now!)}`, tone: 'warning', evidence: 'derived' };
        if (kind === 'onlyBefore') return { id, label: labels.get(id)!, note: 'only in the first run', ghost: true, evidence: 'derived' };
        if (kind === 'onlyAfter') return { id, label: labels.get(id)!, note: 'only in the second run', tone: 'accent', evidence: 'derived' };

        return { id, label: labels.get(id)!, note: now ? describe(now) : undefined, evidence: 'derived' };
    });

    const edgeKeys = new Set<string>();
    const edges: NetworkEdge[] = [];
    const inBefore = new Set(first.edges.map((edge) => `${edge.from}->${edge.to}`));
    const inAfter = new Set(second.edges.map((edge) => `${edge.from}->${edge.to}`));

    for (const edge of [...second.edges, ...first.edges]) {
        const key = `${edge.from}->${edge.to}`;

        if (edgeKeys.has(key) || !kinds.has(edge.from) || !kinds.has(edge.to)) continue;
        edgeKeys.add(key);
        edges.push({ from: edge.from, to: edge.to, tone: inAfter.has(key) && !inBefore.has(key) ? 'accent' : undefined, ghost: inBefore.has(key) && !inAfter.has(key), evidence: 'derived' });
    }

    return { nodes, edges, kinds };
}
