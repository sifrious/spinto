import type { Activity, Entry, ExecutionGraph, GraphEdge, GraphNode, RunDetail, RunStatus, TimelineEvent } from '../../contracts/spinto';
import { entryEnd, isScheduled, runSpan } from './timeline';

/**
 * A run as it stood at one moment, cut from the detail the run page already has, for the page's own graph and timeline
 * to draw (SPEC R90). Pure, and it asks the server for nothing. Only recorded times move it: the store keeps when each
 * entry was reached and when it finished, not when each try ran, so an entry is running from its first reach to its
 * finish, and its earlier tries count only once an observation recorded their end. An event a later record changed
 * reads as it did before that record (`earlier`), and an abandoned entry is pending, with its lapsed scheduled time,
 * until its run ended.
 */

const time = (at: string) => Date.parse(at);

/** From the run's creation to its end, or to when the store was read while it is unfinished. */
export function replaySpan(detail: RunDetail): { start: number; end: number } {
    const span = runSpan(detail);

    return { start: time(span.start), end: Math.max(time(span.start), time(span.end)) };
}

/**
 * The moments a replay stops at, oldest first: the run's creation, each recorded event's time, and the end of the span.
 * Scheduled times aren't among them: they hadn't happened.
 */
export function replayStops(detail: RunDetail): number[] {
    const { start, end } = replaySpan(detail);
    const readAt = detail.run.provenance.readAt;
    const recorded = detail.timeline.filter((event) => !isScheduled(event, readAt)).map((event) => time(event.at));

    return [...new Set([start, ...recorded, end])].filter((at) => at >= start && at <= end).sort((a, b) => a - b);
}

/** The events recorded at or before `at`, each as it read then. */
function timelineAt(detail: RunDetail, at: number): TimelineEvent[] {
    const readAt = detail.run.provenance.readAt;

    return detail.timeline
        .filter((event) => !isScheduled(event, readAt) && time(event.at) <= at)
        .map(({ earlier, ...event }) => (earlier && at < time(earlier.until) ? { ...event, kind: earlier.kind, label: earlier.label, detail: earlier.detail } : event));
}

/** The last event recorded at or before `at`, as it read then, or `null` before the first. */
export function lastRecorded(detail: RunDetail, at: number): TimelineEvent | null {
    return timelineAt(detail, at).sort((a, b) => time(a.at) - time(b.at) || a.seq - b.seq).at(-1) ?? null;
}

/**
 * An entry the run had reached but not finished at `at`: its ending and result hadn't happened. A step counts the tries
 * started by then: those an observation saw end, and the next one once its retry time passed. Until then the retry is
 * scheduled, with the last try's error. A sleep's wake time and a wait's timeout were set when it was reached; an
 * abandoned entry's still applied, so it comes back from `lapsedWakeAt`.
 */
function unfinished(entry: Entry, at: number): Entry {
    const ended = entry.attempts.filter((attempt) => attempt.finishedAt.state === 'value' && time(attempt.finishedAt.value) <= at);
    const last = ended.at(-1);
    const retry = entry.kind === 'step' && last?.retryAt.state === 'value' && time(last.retryAt.value) > at ? last : undefined;
    const lapsed = entry.lapsedWakeAt === undefined ? entry.wakeAt : ({ state: 'value', value: entry.lapsedWakeAt } as const);

    return {
        ...entry,
        status: 'pending',
        statusRaw: 'pending',
        tries: entry.kind === 'step' ? ended.length + (retry ? 0 : 1) : entry.tries,
        attempts: ended,
        finishedAt: { state: 'notYet' },
        durationMs: { state: 'notYet' },
        timedOut: false,
        output: { state: 'notYet' },
        error: retry ? retry.error : { state: 'notYet' },
        wakeAt: entry.kind !== 'step' ? lapsed : retry ? retry.retryAt : { state: 'notYet' },
    };
}

/** The graph cut to the entries reached by `at`, ending at an unknown next step, as an unfinished run's graph does. */
function graphAt(graph: ExecutionGraph, entries: Entry[], status: RunStatus): ExecutionGraph {
    const byId = new Map(entries.map((entry) => [entry.id, entry]));
    const nodes = graph.nodes.flatMap((node): GraphNode[] => {
        if (node.kind === 'start') return [node];

        const entry = byId.get(node.id);

        return entry ? [{ ...node, status: entry.status }] : [];
    });
    const kept = new Set(nodes.map((node) => node.id));
    const column = Math.max(...nodes.map((node) => node.column));
    const frontier: GraphNode = { id: 'run:frontier', entryIndex: null, kind: 'frontier', label: 'Next step unknown', status: null, column: column + 1, lane: 0 };
    const edges: GraphEdge[] = [
        ...graph.edges.filter((edge) => kept.has(edge.from) && kept.has(edge.to)),
        ...nodes.filter((node) => node.column === column).map((node) => ({ from: node.id, to: frontier.id, kind: 'observedSequence' as const })),
    ];

    return { nodes: [...nodes, frontier], edges, frontier: { kind: status === 'waiting' ? 'suspended' : status === 'pending' ? 'queued' : 'running', label: 'Next step unknown' } };
}

/**
 * The run at `at` milliseconds since the epoch: the entries it had reached, each one's ending only if it came by then,
 * the graph cut to those entries, and the timeline up to then. At or after the end of the replay it is the run as read.
 */
export function runAt(detail: RunDetail, at: number): RunDetail {
    const { start, end } = replaySpan(detail);

    if (at >= end) return detail;

    const moment = Math.max(at, start);
    const readAt = detail.run.provenance.readAt;
    const entries = detail.entries
        .filter((entry) => time(entry.startedAt) <= moment)
        .map((entry) => {
            const ended = entry.status === 'pending' ? null : entryEnd(entry, readAt);

            return ended !== null && time(ended) <= moment ? entry : unfinished(entry, moment);
        });
    const open = entries.filter((entry) => entry.status === 'pending');
    const current = open[open.length - 1];
    // As the store reads it: a run is `waiting` while it sleeps or waits.
    const status: RunStatus = entries.length === 0 ? 'pending' : open.some((entry) => entry.kind !== 'step') ? 'waiting' : 'running';
    const activity: Activity = entries.length === 0 ? 'queued' : current?.kind === 'sleep' ? 'sleeping' : status === 'waiting' ? 'awaitingResume' : 'running';
    const timeline = timelineAt(detail, moment);
    const iso = new Date(moment).toISOString();

    return {
        ...detail,
        run: {
            ...detail.run,
            status,
            statusRaw: status,
            activity,
            finishedAt: { state: 'notYet' },
            wakeAt: { state: 'notYet' },
            lastActivityAt: timeline[timeline.length - 1]?.at ?? detail.run.createdAt,
            durationMs: moment - start,
            durationIsFinal: false,
            currentEntry: current ? { state: 'value', value: { id: current.id, index: current.index, kind: current.kind, name: current.name, status: current.status } } : { state: 'none' },
            failure: { state: 'notYet' },
            provenance: { ...detail.run.provenance, readAt: iso },
        },
        output: { state: 'notYet' },
        error: { state: 'notYet' },
        entries,
        timeline,
        graph: graphAt(detail.graph, entries, status),
    };
}
