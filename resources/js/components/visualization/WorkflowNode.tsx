import type { KeyboardEvent, Ref } from 'react';
import type { Entry, Tone } from '../../contracts/spinto';
import { KindIcon } from '../workflows/KindIcon';
import { describeStatus, formatDuration, StatusWord, toneText } from '../ui';
import { UNREAD, entryState, formatTries, kindLabel } from '../workflows/status';
import type { PlacedNode } from './graphLayout';

const accentBorder: Record<Tone, string> = {
    neutral: 'border-l-zinc-400 dark:border-l-zinc-500',
    info: 'border-l-sky-500',
    success: 'border-l-green-500',
    warning: 'border-l-amber-500',
    danger: 'border-l-red-500',
};

export interface WorkflowNodeProps {
    placed: PlacedNode;
    entry: Entry | undefined;
    /** The run's tone, for the end marker. */
    runTone: Tone;
    selected: boolean;
    focusable: boolean;
    /** The node appeared or changed on the last refresh. */
    changed: boolean;
    onSelect: (id: string) => void;
    onFocus: (id: string) => void;
    onKeyDown: (event: KeyboardEvent<HTMLButtonElement>) => void;
    buttonRef: Ref<HTMLButtonElement>;
}

/** One node of the observed graph: an entry, the start or end of the run, or where it stands now. */
export function WorkflowNode({ placed, entry, runTone, selected, focusable, changed, onSelect, onFocus, onKeyDown, buttonRef }: WorkflowNodeProps) {
    const { node } = placed;
    const style = { left: placed.x, top: placed.y, width: placed.width, height: placed.height };
    const ring = selected
        ? 'ring-2 ring-zinc-900 ring-offset-2 ring-offset-zinc-50 dark:ring-white dark:ring-offset-zinc-900'
        : changed
          ? 'ring-2 ring-sky-400/70 ring-offset-1 ring-offset-zinc-50 dark:ring-offset-zinc-900'
          : '';
    const motion = changed ? 'motion-safe:starting:opacity-0 motion-safe:starting:translate-y-1' : '';
    const common = {
        ref: buttonRef,
        type: 'button' as const,
        style,
        tabIndex: focusable ? 0 : -1,
        'data-node': node.id,
        'data-selected': selected || undefined,
        'data-changed': changed || undefined,
        'aria-pressed': selected,
        onClick: () => onSelect(node.id),
        onFocus: () => onFocus(node.id),
        onKeyDown,
    };
    const base =
        'absolute text-left transition-[box-shadow,opacity,translate] duration-500 motion-reduce:transition-none';

    if (node.kind === 'start' || node.kind === 'end') {
        const tone = node.kind === 'end' ? runTone : 'neutral';

        return (
            <button
                {...common}
                aria-label={node.kind === 'start' ? `Run started` : `Run ended: ${node.label}`}
                className={`${base} ${ring} ${motion} flex items-center justify-center gap-1.5 rounded-full border border-zinc-200 bg-white px-3 text-xs font-medium shadow-xs hover:border-zinc-300 dark:border-zinc-700 dark:bg-zinc-800 dark:hover:border-zinc-600 ${toneText[tone]}`}
            >
                <KindIcon kind={node.kind} className="size-3.5" />
                <span>{node.label}</span>
            </button>
        );
    }

    if (node.kind === 'frontier') {
        return (
            <button
                {...common}
                aria-label={
                    node.id === UNREAD
                        ? `${node.label}. The journal is longer than Spinto reads.`
                        : `${node.label}. The runtime records a step only when a try ends, and Spinto doesn't guess what comes next.`
                }
                className={`${base} ${ring} ${motion} flex items-center gap-2 rounded-lg border border-dashed border-zinc-300 bg-transparent px-3 text-xs text-zinc-500 hover:border-zinc-400 dark:border-zinc-600 dark:text-zinc-400 dark:hover:border-zinc-500`}
            >
                <KindIcon kind="frontier" className="size-4 shrink-0" />
                <span className="line-clamp-2 leading-4">{node.label}</span>
            </button>
        );
    }

    const state = entry ? entryState(entry) : (node.status ?? 'unknown');
    const { tone } = describeStatus({ status: state, raw: entry?.statusRaw });
    const kind = kindLabel(node.kind, entry?.kindRaw);
    const tries = entry && entry.kind === 'step' && entry.tries > 1 ? entry.tries : null;
    const duration = entry?.durationMs.state === 'value' ? formatDuration(entry.durationMs.value) : null;

    return (
        <button
            {...common}
            title={node.label}
            className={`${base} ${ring} ${motion} flex flex-col justify-between rounded-lg border border-l-[3px] border-zinc-200 bg-white px-3 py-2 shadow-xs hover:border-zinc-300 dark:border-zinc-700 dark:bg-zinc-800 dark:hover:border-zinc-600 ${accentBorder[tone]}`}
        >
            <span className="flex min-w-0 items-center gap-1.5">
                <KindIcon kind={node.kind} className="size-3.5 shrink-0 text-zinc-400 dark:text-zinc-500" />
                {/* The button's name is its own text, read in order: "step, charge card, completed, 3 tries, 15.1s". */}
                <span className="sr-only">{kind}, </span>
                <span className="truncate text-[13px] leading-5 font-medium text-zinc-900 dark:text-white">{node.label}</span>
                <span className="sr-only">, </span>
            </span>
            <span className="flex min-w-0 items-center justify-between gap-2 text-xs leading-4">
                <StatusWord key={state} status={state} raw={entry?.statusRaw} className={`motion-safe:transition-opacity motion-safe:duration-500 ${changed ? 'motion-safe:starting:opacity-0' : ''}`} />
                <span className="flex shrink-0 items-center gap-1.5 text-zinc-500 tabular-nums dark:text-zinc-400">
                    {tries && (
                        <>
                            <span aria-hidden="true" className="rounded bg-amber-100 px-1 font-medium text-amber-800 dark:bg-amber-400/15 dark:text-amber-300" title={formatTries(tries)}>
                                ×{tries}
                            </span>
                            <span className="sr-only">, {formatTries(tries)}</span>
                        </>
                    )}
                    {duration && (
                        <>
                            <span className="sr-only">, </span>
                            <span className="font-mono">{duration}</span>
                        </>
                    )}
                </span>
            </span>
        </button>
    );
}
