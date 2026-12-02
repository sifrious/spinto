import { type KeyboardEvent, memo, useMemo, useRef, useState } from 'react';
import type { Entry, ExecutionGraph, GraphNode, Tone } from '../../contracts/spinto';
import { KindIcon } from '../workflows/KindIcon';
import { StatusWord } from '../workflows/StatusBadge';
import { formatDuration, formatTries } from '../workflows/format';
import { directionForKey, keyOrigin, listNeighbour } from '../workflows/selection';
import { entryStateLabel, entryTone, kindLabel, toneText } from '../workflows/status';
import { readingOrder } from './graphLayout';

export interface GraphListProps {
    graph: ExecutionGraph;
    entries: Entry[];
    runTone: Tone;
    selected: string | null;
    onSelect: (id: string | null) => void;
}

/**
 * The execution graph as an ordered list: the same nodes in the same order, with entries that
 * overlapped in time grouped under one step. For screen readers and narrow screens.
 */
export const GraphList = memo(function GraphList({ graph, entries, runTone, selected, onSelect }: GraphListProps) {
    const entryById = useMemo(() => new Map(entries.map((entry) => [entry.id, entry])), [entries]);
    const order = useMemo(() => readingOrder(graph), [graph]);
    const ids = useMemo(() => order.map((node) => node.id), [order]);
    const columns = useMemo(() => {
        const grouped = new Map<number, GraphNode[]>();

        for (const node of order) grouped.set(node.column, [...(grouped.get(node.column) ?? []), node]);

        return [...grouped.values()];
    }, [order]);
    const buttons = useRef(new Map<string, HTMLButtonElement>());
    const [focused, setFocused] = useState<string | null>(null);
    const tabStop = [focused, selected, ids[0]].find((id): id is string => typeof id === 'string' && ids.includes(id));

    const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
        if (event.key === 'Escape') {
            event.preventDefault();
            onSelect(null);

            return;
        }

        const direction = directionForKey(event.key);

        if (!direction) return;

        event.preventDefault();

        const next = listNeighbour(ids, keyOrigin(buttons.current, event.currentTarget) ?? focused ?? selected, direction);

        if (next) {
            setFocused(next);
            buttons.current.get(next)?.focus();
        }
    };

    const item = (node: GraphNode) => {
        const entry = entryById.get(node.id);
        const tone = node.kind === 'end' ? runTone : entry ? entryTone(entry) : 'neutral';
        const state = entry ? entryStateLabel(entry) : null;
        const isSelected = node.id === selected;

        return (
            <button
                type="button"
                ref={(element) => {
                    if (element) buttons.current.set(node.id, element);
                    else buttons.current.delete(node.id);
                }}
                tabIndex={node.id === tabStop ? 0 : -1}
                aria-pressed={isSelected}
                data-node={node.id}
                onClick={() => onSelect(node.id)}
                onFocus={() => setFocused(node.id)}
                onKeyDown={onKeyDown}
                className={`flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left text-sm outline-none focus-visible:outline-2 focus-visible:outline-sky-500 ${
                    isSelected ? 'bg-zinc-900/5 ring-1 ring-zinc-900/20 dark:bg-white/10 dark:ring-white/20' : 'hover:bg-zinc-900/[0.03] dark:hover:bg-white/5'
                }`}
            >
                <KindIcon kind={node.kind} className="size-4 shrink-0 text-zinc-400 dark:text-zinc-500" />
                <span className="min-w-0 flex-1">
                    <span className="block truncate font-medium text-zinc-900 dark:text-white">{node.label}</span>
                    <span className="block text-xs text-zinc-500 dark:text-zinc-400">{kindLabel(node.kind, entry?.kindRaw)}</span>
                </span>
                {state && <StatusWord tone={tone} label={state} className={`shrink-0 text-xs ${toneText[tone]}`} />}
                {entry && entry.kind === 'step' && entry.tries > 1 && <span className="shrink-0 text-xs text-amber-700 dark:text-amber-300">{formatTries(entry.tries)}</span>}
                {entry?.durationMs.state === 'value' && (
                    <span className="w-16 shrink-0 text-right font-mono text-xs text-zinc-500 tabular-nums dark:text-zinc-400">{formatDuration(entry.durationMs.value)}</span>
                )}
            </button>
        );
    };

    return (
        <ol aria-label="Execution order" className="space-y-0.5 rounded-xl border border-zinc-200 p-1.5 dark:border-zinc-700" data-graph-list>
            {columns.map((nodes) =>
                nodes.length === 1 ? (
                    <li key={nodes[0]!.id}>{item(nodes[0]!)}</li>
                ) : (
                    <li key={nodes.map((node) => node.id).join('|')}>
                        <p className="px-3 pt-2 pb-1 text-xs text-zinc-500 dark:text-zinc-400">These {nodes.length} overlapped in time:</p>
                        <ul className="ms-4 border-s border-zinc-200 ps-1 dark:border-zinc-700">
                            {nodes.map((node) => (
                                <li key={node.id}>{item(node)}</li>
                            ))}
                        </ul>
                    </li>
                ),
            )}
        </ol>
    );
});
