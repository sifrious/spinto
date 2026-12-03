import { type KeyboardEvent, memo, useCallback, useEffect, useId, useMemo, useRef, useState } from 'react';
import type { Entry, ExecutionGraph, Tone } from '../../contracts/spinto';
import { directionForKey, graphNeighbour, keyOrigin } from '../workflows/selection';
import { EdgeMarkers, WorkflowEdge } from './WorkflowEdge';
import { WorkflowNode } from './WorkflowNode';
import { layoutGraph } from './graphLayout';

export interface WorkflowGraphProps {
    graph: ExecutionGraph;
    entries: Entry[];
    runTone: Tone;
    selected: string | null;
    changed: ReadonlySet<string>;
    onSelect: (id: string | null) => void;
    reducedMotion: boolean;
}

/**
 * The run as observed: plain HTML nodes over an SVG of connectors, laid out by column and lane.
 * It scrolls sideways when the run is wider than the screen. Arrow keys move between nodes, Enter
 * selects, Escape clears.
 */
export const WorkflowGraph = memo(function WorkflowGraph({ graph, entries, runTone, selected, changed, onSelect, reducedMotion }: WorkflowGraphProps) {
    const layout = useMemo(() => layoutGraph(graph), [graph]);
    const entryById = useMemo(() => new Map(entries.map((entry) => [entry.id, entry])), [entries]);
    const scroller = useRef<HTMLDivElement>(null);
    const buttons = useRef(new Map<string, HTMLButtonElement>());
    const [focused, setFocused] = useState<string | null>(null);
    const hint = useId();

    const frontier = graph.nodes.find((node) => node.id === 'run:frontier')?.id ?? null;
    const tabStop = [focused, selected, frontier, layout.nodes[0]?.node.id].find(
        (id): id is string => typeof id === 'string' && layout.nodes.some((placed) => placed.node.id === id),
    );

    const reveal = useCallback(
        (id: string, smooth: boolean) => {
            const container = scroller.current;
            const placed = layout.nodes.find((candidate) => candidate.node.id === id);

            if (!container || !placed || typeof container.scrollTo !== 'function') return;

            const margin = 48;
            const left = container.scrollLeft;
            const right = left + container.clientWidth;

            if (placed.x - margin < left || placed.x + placed.width + margin > right) {
                container.scrollTo({ left: Math.max(0, placed.x - container.clientWidth / 2 + placed.width / 2), behavior: smooth ? 'smooth' : 'auto' });
            }
        },
        [layout],
    );

    // Open where the action is: the selection, or the frontier of an unfinished run.
    useEffect(() => {
        const target = selected ?? frontier;

        if (target) reveal(target, false);
        // Only on mount: later moves follow the selection below.
    }, []);

    useEffect(() => {
        if (selected) reveal(selected, !reducedMotion);
    }, [selected, reveal, reducedMotion]);

    // As a live run records entries the frontier moves right; keep it in view unless the viewer
    // is looking at something else.
    const frontierColumn = layout.nodes.find((placed) => placed.node.id === frontier)?.node.column ?? null;
    const firstColumn = useRef(frontierColumn);

    useEffect(() => {
        if (frontier === null || frontierColumn === firstColumn.current || selected !== null) return;

        firstColumn.current = frontierColumn;
        reveal(frontier, !reducedMotion);
        // Only when the frontier moves, not when the selection or motion setting changes.
    }, [frontierColumn]);

    const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
        if (event.key === 'Escape') {
            event.preventDefault();
            onSelect(null);

            return;
        }

        const direction = directionForKey(event.key);

        if (!direction) return;

        event.preventDefault();

        const next = graphNeighbour(graph, keyOrigin(buttons.current, event.currentTarget) ?? focused ?? selected, direction);

        if (next) {
            setFocused(next);
            buttons.current.get(next)?.focus();
            reveal(next, !reducedMotion);
        }
    };

    const touchesSelection = (from: string, to: string) => selected !== null && (from === selected || to === selected);

    return (
        <div className="relative">
            <p id={hint} className="sr-only">
                Use the arrow keys to move between nodes, Enter to inspect one, and Escape to clear the selection.
            </p>
            <div
                ref={scroller}
                role="group"
                aria-label="Execution graph"
                aria-describedby={hint}
                className="overflow-x-auto overscroll-x-contain rounded-xl border border-zinc-200 bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900/60"
                data-graph
            >
                <div className="relative" style={{ width: layout.width, height: layout.height, minWidth: '100%' }}>
                    <svg
                        aria-hidden="true"
                        className="pointer-events-none absolute inset-0 overflow-visible"
                        width={layout.width}
                        height={layout.height}
                        viewBox={`0 0 ${layout.width} ${layout.height}`}
                    >
                        <EdgeMarkers />
                        {layout.edges.map((edge) => (
                            <WorkflowEdge key={edge.id} edge={edge} highlighted={touchesSelection(edge.from, edge.to)} />
                        ))}
                    </svg>
                    {layout.nodes.map((placed) => (
                        <WorkflowNode
                            key={placed.node.id}
                            placed={placed}
                            entry={entryById.get(placed.node.id)}
                            runTone={runTone}
                            selected={placed.node.id === selected}
                            focusable={placed.node.id === tabStop}
                            changed={changed.has(placed.node.id)}
                            onSelect={onSelect}
                            onFocus={setFocused}
                            onKeyDown={onKeyDown}
                            buttonRef={(element) => {
                                if (element) buttons.current.set(placed.node.id, element);
                                else buttons.current.delete(placed.node.id);
                            }}
                        />
                    ))}
                </div>
            </div>
        </div>
    );
});
