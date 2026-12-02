import type { EntryStatus, GraphNode, RunDetail, Tone } from '../../../contracts/spinto';
import { evidenceOfSource } from '../core/evidence';
import type { NetworkInput, NetworkNode } from '../fields/networkLayout';
import type { ReplayFrame } from './replay';

const statusTone: Record<string, Tone> = { completed: 'success', failed: 'danger', pending: 'info', running: 'info', waiting: 'info', sleeping: 'info' };

/**
 * The run's execution graph as a network, placed by the same columns and lanes the run page uses. With a replay frame,
 * each entry takes the state it had at that moment, and entries the run hadn't reached yet are drawn as ghosts, so the
 * replay never shows a step before it happened.
 */
export function runNetwork(detail: RunDetail, frame?: ReplayFrame): NetworkInput {
    const entries = new Map(detail.entries.map((entry) => [entry.id, entry]));

    const nodes: NetworkNode[] = detail.graph.nodes.map((node: GraphNode) => {
        const entry = entries.get(node.id);
        const replayed = frame?.entries.get(node.id);
        const status: EntryStatus | string | null = replayed ?? node.status;
        const reached = replayed === undefined || replayed !== 'notReached';

        if (node.kind === 'start' || node.kind === 'end') {
            const shown = node.kind === 'start' || !frame || frame.run === 'completed' || frame.run === 'failed' || frame.run === 'cancelled';

            return { id: node.id, label: node.label, at: [node.column, node.lane], ghost: !shown, evidence: 'recorded' };
        }

        if (node.kind === 'frontier') {
            return { id: node.id, label: node.label, at: [node.column, node.lane], ghost: true, evidence: 'unknown' };
        }

        return {
            id: node.id,
            label: node.label,
            note: reached && status ? String(status).replace(/([A-Z])/g, ' $1').toLowerCase() : 'not reached yet',
            badge: entry && entry.tries > 1 && (!frame || replayed === 'completed' || replayed === 'failed') ? `×${entry.tries}` : undefined,
            tone: reached && status ? (statusTone[status] ?? 'neutral') : undefined,
            ghost: !reached,
            evidence: entry ? evidenceOfSource(entry.provenance.source) : 'recorded',
            at: [node.column, node.lane],
        };
    });

    return { nodes, edges: detail.graph.edges.map((edge) => ({ from: edge.from, to: edge.to, evidence: nodes.find((node) => node.id === edge.to)?.ghost ? 'unknown' : undefined })) };
}
