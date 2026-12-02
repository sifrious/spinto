import type { Entry, RunDetail, TimelineEvent } from '../../contracts/spinto';
import { toMillis } from './format';

/**
 * Groups the run's timeline by journal entry, in the order the run reached them, and finds the
 * stretches where nothing was recorded. Pure: everything here comes from stored timestamps.
 */

/** Gaps shorter than this between entries are a worker picking up the next job, not news. */
export const GAP_THRESHOLD_MS = 5000;

export type TimelineItem =
    | { type: 'run'; key: string; events: TimelineEvent[] }
    | { type: 'entry'; key: string; entry: Entry; events: TimelineEvent[]; start: string; end: string | null }
    | { type: 'gap'; key: string; from: string; to: string; ms: number };

/** A scheduled time hasn't happened: the runtime will act then, if nothing changes first. */
export function isScheduled(event: TimelineEvent, readAt: string): boolean {
    return event.kind === 'scheduled' || toMillis(event.at) > toMillis(readAt);
}

function byTime(a: TimelineEvent, b: TimelineEvent): number {
    return toMillis(a.at) - toMillis(b.at) || a.seq - b.seq;
}

/** When an entry stopped occupying the run: its finish, or the read time while it is still pending. */
export function entryEnd(entry: Entry, readAt: string): string | null {
    if (entry.finishedAt.state === 'value') return entry.finishedAt.value;

    return entry.status === 'pending' ? readAt : null;
}

export function groupTimeline(detail: RunDetail): TimelineItem[] {
    const readAt = detail.run.provenance.readAt;
    const events = [...detail.timeline].sort(byTime);
    const byEntry = new Map<string, TimelineEvent[]>();
    const runEvents: TimelineEvent[] = [];

    for (const event of events) {
        if (event.entryId === null) runEvents.push(event);
        else byEntry.set(event.entryId, [...(byEntry.get(event.entryId) ?? []), event]);
    }

    type Positioned = { at: number; seq: number; item: TimelineItem };
    const positioned: Positioned[] = [];

    for (const entry of detail.entries) {
        const own = byEntry.get(entry.id) ?? [];
        const start = own.find((event) => !isScheduled(event, readAt))?.at ?? entry.startedAt;

        positioned.push({
            at: toMillis(start),
            seq: own[0]?.seq ?? Number.MAX_SAFE_INTEGER,
            item: { type: 'entry', key: entry.id, entry, events: own, start, end: entryEnd(entry, readAt) },
        });
    }

    // Events for entries the journal doesn't list still show, as run events, rather than vanish.
    const known = new Set(detail.entries.map((entry) => entry.id));
    const orphans = [...byEntry.entries()].filter(([id]) => !known.has(id)).flatMap(([, own]) => own);

    for (const event of [...runEvents, ...orphans].sort(byTime)) {
        positioned.push({ at: toMillis(event.at), seq: event.seq, item: { type: 'run', key: `run:${event.seq}`, events: [event] } });
    }

    positioned.sort((a, b) => a.at - b.at || a.seq - b.seq);

    return withGaps(
        positioned.map((entry) => entry.item),
        readAt,
    );
}

/**
 * Adds a gap item wherever the run went `GAP_THRESHOLD_MS` or longer with no entry in progress and
 * nothing recorded: a worker that stopped mid-step leaves exactly this behind.
 */
function withGaps(items: TimelineItem[], readAt: string): TimelineItem[] {
    const result: TimelineItem[] = [];
    let busyUntil: { at: string; ms: number } | null = null;

    for (const item of items) {
        const start = item.type === 'entry' ? item.start : item.type === 'run' ? item.events[0]?.at : null;
        const scheduledOnly = item.type === 'run' && item.events.every((event) => isScheduled(event, readAt));

        if (start && busyUntil && !scheduledOnly) {
            const ms = toMillis(start) - busyUntil.ms;

            if (ms >= GAP_THRESHOLD_MS) {
                result.push({ type: 'gap', key: `gap:${busyUntil.at}`, from: busyUntil.at, to: start, ms });
            }
        }

        result.push(item);

        if (scheduledOnly) continue;

        const end =
            item.type === 'entry'
                ? (item.end ?? item.start)
                : item.type === 'run'
                  ? item.events[item.events.length - 1]?.at
                  : null;

        if (end && (!busyUntil || toMillis(end) > busyUntil.ms)) {
            busyUntil = { at: end, ms: toMillis(end) };
        }
    }

    return result;
}

/** The entry IDs in timeline order, for keyboard movement. */
export function timelineEntryIds(items: TimelineItem[]): string[] {
    return items.flatMap((item) => (item.type === 'entry' ? [item.key] : []));
}

/** The span the run covers: created until finished, or until the store was read. */
export function runSpan(detail: RunDetail): { start: string; end: string } {
    const { run } = detail;

    return {
        start: run.createdAt,
        end: run.finishedAt.state === 'value' ? run.finishedAt.value : run.provenance.readAt,
    };
}
