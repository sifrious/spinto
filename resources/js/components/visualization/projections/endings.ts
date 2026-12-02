import type { ExecutionGraph, RunDetail } from '../../../contracts/spinto';

/**
 * A run's graph with its end node named by how the run ended (`run:end:completed`, `run:end:failed`), for views that
 * put several runs in one picture. Every run's graph calls its end `run:end`; joined as one node, a run that failed at
 * its first step would drag "Completed" back to the start for every other run.
 */
export function graphOf(detail: RunDetail): ExecutionGraph {
    const end = detail.graph.nodes.find((node) => node.kind === 'end');

    if (!end) return detail.graph;

    const id = `run:end:${end.label.toLowerCase().replace(/[^a-z]+/g, '-')}`;
    const rename = (value: string) => (value === end.id ? id : value);

    return {
        ...detail.graph,
        nodes: detail.graph.nodes.map((node) => (node.id === end.id ? { ...node, id } : node)),
        edges: detail.graph.edges.map((edge) => ({ ...edge, from: rename(edge.from), to: rename(edge.to) })),
    };
}
