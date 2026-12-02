import type { PlacedEdge } from './graphLayout';

/** A connector between two nodes: "this was reached after that finished". Dashed into the unknown. */
export function WorkflowEdge({ edge, highlighted }: { edge: PlacedEdge; highlighted: boolean }) {
    return (
        <path
            d={edge.path}
            fill="none"
            strokeWidth={highlighted ? 2 : 1.5}
            strokeDasharray={edge.dashed ? '4 4' : undefined}
            strokeLinecap="round"
            markerEnd={edge.dashed ? undefined : `url(#spinto-arrow${highlighted ? '-strong' : ''})`}
            className={highlighted ? 'stroke-zinc-500 dark:stroke-zinc-400' : 'stroke-zinc-300 dark:stroke-zinc-600'}
            data-edge={edge.id}
        />
    );
}

/** Arrowheads for the edges, defined once per graph. */
export function EdgeMarkers() {
    return (
        <defs>
            <marker id="spinto-arrow" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
                <path d="M 0 0 L 8 4 L 0 8 z" className="fill-zinc-300 dark:fill-zinc-600" />
            </marker>
            <marker id="spinto-arrow-strong" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
                <path d="M 0 0 L 8 4 L 0 8 z" className="fill-zinc-500 dark:fill-zinc-400" />
            </marker>
        </defs>
    );
}
