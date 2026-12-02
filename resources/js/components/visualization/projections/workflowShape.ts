import type { RunDetail, Tone } from '../../../contracts/spinto';
import type { NetworkEdge, NetworkInput, NetworkNode } from '../fields/networkLayout';
import { graphOf } from './endings';

/**
 * A workflow's shape as its runs actually went: every entry any of the given runs reached, joined in the order runs
 * reached them, with how many runs took each path. It is derived from runs, not declared by the application, so a
 * branch no run has taken yet isn't in it, and the view says how many runs it was built from. Runs that ended
 * differently end at different nodes, so a run that failed at its first step doesn't pull "Completed" back with it.
 * Line weight is the number of runs that took a path.
 */
export interface WorkflowShape extends NetworkInput {
    runs: number;
}

export function workflowShape(details: RunDetail[]): WorkflowShape {
    const seen = new Map<string, { label: string; column: number; runs: number; failed: number; maxTries: number; kind: string }>();
    const edges = new Map<string, { from: string; to: string; runs: number }>();

    for (const detail of details) {
        const entries = new Map(detail.entries.map((entry) => [entry.id, entry]));
        const graph = graphOf(detail);

        for (const node of graph.nodes) {
            if (node.kind === 'frontier') continue;

            const entry = entries.get(node.id);
            const current = seen.get(node.id) ?? { label: node.label, column: node.column, runs: 0, failed: 0, maxTries: 0, kind: node.kind };

            current.runs++;
            current.column = Math.min(current.column, node.column);
            if (entry?.status === 'failed') current.failed++;
            current.maxTries = Math.max(current.maxTries, entry?.tries ?? 0);
            seen.set(node.id, current);
        }

        for (const edge of graph.edges) {
            if (!seen.has(edge.from) || !seen.has(edge.to)) continue;

            const key = `${edge.from}->${edge.to}`;
            const current = edges.get(key) ?? { from: edge.from, to: edge.to, runs: 0 };
            current.runs++;
            edges.set(key, current);
        }
    }

    const nodes: NetworkNode[] = [...seen.entries()]
        .sort(([, a], [, b]) => a.column - b.column)
        .map(([id, node]) => {
            const tone: Tone | undefined = node.failed > 0 || id === 'run:end:failed' ? 'danger' : node.maxTries > 1 ? 'warning' : undefined;
            const parts = [`${node.runs} of ${details.length} runs`];

            if (node.failed > 0) parts.push(`${node.failed} failed`);

            return {
                id,
                label: node.label,
                note: node.kind === 'start' ? undefined : parts.join(', '),
                badge: node.maxTries > 1 ? `≤×${node.maxTries}` : undefined,
                tone,
                evidence: 'derived',
            };
        });

    const placed: NetworkEdge[] = [...edges.values()].map((edge) => ({ from: edge.from, to: edge.to, weight: edge.runs, evidence: 'derived' }));

    return { nodes, edges: placed, runs: details.length };
}
