import { Badge } from '@fluxui-dev/react';
import { type KeyboardEvent, type ReactNode, memo, useId, useMemo, useRef, useState } from 'react';
import type { RunDetail, TimelineEvent, TimelineKind } from '../../contracts/spinto';
import { Duration, StatusWord, Time, between, formatDuration, formatOffset, isOverdue, scheduledPhrase, toneDot, toneFor } from '../ui';
import { DurationBar } from '../visualization/DurationBar';
import { KindIcon } from './KindIcon';
import { entryBar } from './bars';
import { directionForKey, keyOrigin, listNeighbour } from './selection';
import { entryState, kindLabel } from './status';
import { type TimelineItem, groupTimeline, isScheduled, runSpan, timelineEntryIds } from './timeline';

/** What each timeline event is called, for the page and its exported image. */
export const eventWords: Partial<Record<TimelineKind, string>> = {
    runCreated: 'Run created',
    entryReached: 'Reached',
    entryCompleted: 'Finished',
    entryFailed: 'Failed',
    retryScheduled: 'Retry scheduled',
    sleepScheduled: 'Sleep scheduled',
    waitResumed: 'Resumed',
    waitTimedOut: 'Timed out',
    runCompleted: 'Run completed',
    runFailed: 'Run failed',
    runCancelled: 'Run cancelled',
};

export const runEventStatus: Partial<Record<TimelineKind, string>> = {
    runCompleted: 'completed',
    runFailed: 'failed',
    runCancelled: 'cancelled',
};

export interface ExecutionTimelineProps {
    detail: RunDetail;
    selected: string | null;
    changed: ReadonlySet<string>;
    onSelect: (id: string | null) => void;
    /** The viewer's clock, for "in 4 s"; ticks while the run is unfinished. */
    now: number;
}

/**
 * Every time the store recorded, oldest first, grouped by journal entry. Offsets count from when
 * the run was created; each `<time>` carries the stored UTC value and the column it came from.
 */
export const ExecutionTimeline = memo(function ExecutionTimeline({ detail, selected, changed, onSelect, now }: ExecutionTimelineProps) {
    const items = useMemo(() => groupTimeline(detail), [detail]);
    const ids = useMemo(() => timelineEntryIds(items), [items]);
    const span = useMemo(() => runSpan(detail), [detail]);
    const readAt = detail.run.provenance.readAt;
    const origin = detail.run.createdAt;
    const buttons = useRef(new Map<string, HTMLButtonElement>());
    const [focused, setFocused] = useState<string | null>(null);
    const tabStop = [focused, selected, ids[0]].find((id): id is string => typeof id === 'string' && ids.includes(id));
    const hint = useId();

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

    const eventRow = (event: TimelineEvent) => {
        const scheduled = isScheduled(event, readAt);
        const overdue = scheduled && isOverdue(event.at, now);
        const word = event.kind === 'scheduled' ? event.label : (eventWords[event.kind] ?? event.label);

        return (
            <li key={event.seq} className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5" data-event={event.kind} data-scheduled={scheduled || undefined}>
                {scheduled && (
                    <Badge size="sm" color={overdue ? 'amber' : 'sky'} className="self-center">
                        {overdue ? 'overdue' : 'scheduled'}
                    </Badge>
                )}
                <span className={scheduled ? 'text-zinc-500 italic dark:text-zinc-400' : 'text-zinc-700 dark:text-zinc-200'}>{word}</span>
                {event.detail && <span className="text-zinc-500 dark:text-zinc-400">{withTimes(event.detail)}</span>}
                <span className="ms-auto inline-flex items-baseline gap-2 font-mono text-xs text-zinc-500 tabular-nums dark:text-zinc-400">
                    {scheduled ? (
                        <span>{scheduledPhrase(event.at, now)}</span>
                    ) : (
                        <span title="Offset from when the run was created">{formatOffset(between(origin, event.at))}</span>
                    )}
                    <Time value={event.at} format="clock" field={event.field} className="text-zinc-500 dark:text-zinc-400" />
                </span>
            </li>
        );
    };

    const renderItem = (item: TimelineItem) => {
        if (item.type === 'gap') {
            return (
                <li key={item.key} className="relative ps-8" data-gap>
                    <span aria-hidden="true" className="absolute top-1.5 left-[7px] size-[9px] rounded-full border border-dotted border-zinc-400 bg-white dark:border-zinc-500 dark:bg-zinc-900" />
                    <p className="text-sm text-zinc-600 dark:text-zinc-300">Nothing recorded for {formatDuration(item.ms)}</p>
                    <p className="mt-0.5 text-xs text-zinc-500 dark:text-zinc-400">
                        No entry was in progress from <Time value={item.from} format="clock" /> to <Time value={item.to} format="clock" />. A try that never ended, such as one a stopped worker was running,
                        leaves no record.
                    </p>
                    <DurationBar className="mt-2" span={span} segments={[{ from: item.from, to: item.to, variant: 'gap', tone: 'neutral', label: 'nothing recorded' }]} />
                </li>
            );
        }

        if (item.type === 'run') {
            const event = item.events[0]!;
            const tone = toneFor(runEventStatus[event.kind]);

            return (
                <li key={item.key} className="relative ps-8" data-run-event={event.kind}>
                    <span aria-hidden="true" className={`absolute top-1.5 left-[7px] size-[9px] rounded-full ring-4 ring-white dark:ring-zinc-900 ${toneDot[tone]}`} />
                    <ol className="text-sm">{item.events.map(eventRow)}</ol>
                </li>
            );
        }

        const { entry } = item;
        const state = entryState(entry);
        const tone = toneFor(state);
        const isSelected = selected === entry.id;
        const bar = entryBar(entry, readAt, now);
        const isChanged = changed.has(entry.id);

        return (
            <li
                key={item.key}
                className={`relative rounded-lg ps-8 pe-2 pt-1.5 pb-2.5 transition-[background-color,box-shadow] duration-500 motion-reduce:transition-none ${
                    isSelected ? 'bg-zinc-900/[0.04] ring-1 ring-zinc-900/10 dark:bg-white/[0.06] dark:ring-white/10' : ''
                } ${isChanged ? 'motion-safe:starting:opacity-0 ring-1 ring-sky-400/60' : ''}`}
                data-entry={entry.id}
                data-selected={isSelected || undefined}
                data-changed={isChanged || undefined}
            >
                <span aria-hidden="true" className={`absolute top-3 left-[7px] size-[9px] rounded-full ring-4 ring-white dark:ring-zinc-900 ${toneDot[tone]}`} />
                <button
                    type="button"
                    ref={(element) => {
                        if (element) buttons.current.set(entry.id, element);
                        else buttons.current.delete(entry.id);
                    }}
                    tabIndex={entry.id === tabStop ? 0 : -1}
                    aria-pressed={isSelected}
                    aria-describedby={hint}
                    onClick={() => onSelect(entry.id)}
                    onFocus={() => setFocused(entry.id)}
                    onKeyDown={onKeyDown}
                    className="-mx-1 flex w-[calc(100%+0.5rem)] min-w-0 items-center gap-2 rounded-md px-1 py-1 text-left outline-none hover:bg-zinc-900/[0.03] focus-visible:outline-2 focus-visible:outline-sky-500 dark:hover:bg-white/5"
                >
                    <KindIcon kind={entry.kind} className="size-4 shrink-0 text-zinc-400 dark:text-zinc-500" />
                    <span className="min-w-0 truncate text-sm font-medium text-zinc-900 dark:text-white">{entry.name}</span>
                    <span className="sr-only shrink-0 text-xs text-zinc-500 sm:not-sr-only dark:text-zinc-400">{kindLabel(entry.kind, entry.kindRaw)}</span>
                    <span className="ms-auto flex shrink-0 items-center gap-3 text-xs">
                        <StatusWord key={state} status={state} raw={entry.statusRaw} className={isChanged ? 'motion-safe:transition-opacity motion-safe:duration-500 motion-safe:starting:opacity-0' : undefined} />
                        <span className="min-w-16 text-right font-mono text-zinc-500 tabular-nums dark:text-zinc-400">
                            {entry.durationMs.state === 'value' ? (
                                <Duration ms={entry.durationMs.value} figure />
                            ) : entry.status === 'pending' ? (
                                // The caption under the bar says "so far"; here it would crowd out the entry's name.
                                <span className="italic" title="So far, as of the last read">
                                    <Duration ms={between(entry.startedAt, readAt)} figure />
                                </span>
                            ) : null}
                        </span>
                    </span>
                </button>
                <DurationBar className="mt-1.5" span={span} segments={bar.segments} />
                {bar.caption && <p className="mt-1.5 text-xs text-zinc-500 dark:text-zinc-400">{bar.caption}</p>}
                {item.events.length > 0 && <ol className="mt-2 space-y-1 text-sm">{item.events.map(eventRow)}</ol>}
            </li>
        );
    };

    return (
        <div className="relative">
            <p id={hint} className="sr-only">
                Use the up and down arrow keys to move between entries, Enter to inspect one, and Escape to clear the selection.
            </p>
            <span aria-hidden="true" className="absolute top-2 bottom-2 left-[11px] w-px bg-zinc-200 dark:bg-zinc-700" />
            <ol aria-label="Timeline" className="relative space-y-2" data-timeline>
                {items.map(renderItem)}
            </ol>
        </div>
    );
});

const ISO_TIME = /\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z/g;

/** The reader's sentence, with any UTC timestamp in it shown as a `<time>` in the viewer's format. */
export function withTimes(text: string): ReactNode[] {
    const parts: ReactNode[] = [];
    let last = 0;

    for (const match of text.matchAll(ISO_TIME)) {
        parts.push(text.slice(last, match.index));
        parts.push(<Time key={match.index} value={match[0]} format="date" />);
        last = match.index + match[0].length;
    }

    parts.push(text.slice(last));

    return parts;
}
