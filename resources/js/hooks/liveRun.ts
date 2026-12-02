import type { RunDetail } from '../contracts/spinto';

/**
 * The pure half of live refresh: what counts as a change, what changed, and how long to wait
 * after a failed refresh. `useLiveRun` holds the state.
 */

/**
 * A key that changes only when what the runtime recorded changes. The read time and the elapsed
 * duration of an unfinished run move on every read, so they are left out: an unchanged refresh
 * keeps the same key and nothing re-renders or animates.
 */
export function contentKey(detail: RunDetail): string {
    const { run } = detail;

    return JSON.stringify([
        run.status,
        run.statusRaw,
        run.activity,
        run.lastActivityAt,
        run.wakeAt,
        run.finishedAt,
        run.attributes,
        run.waitingFor,
        run.purged,
        detail.entries.length,
        detail.entries.map((entry) => [entry.id, entry.statusRaw, entry.tries, entry.finishedAt, entry.wakeAt, entry.error.state]),
        detail.waits.map((wait) => [wait.token, wait.state, wait.resumedAt]),
        detail.timeline.length,
        detail.output.state,
        detail.error.state,
        detail.evidence.map((check) => [check.id, check.outcome]),
    ]);
}

export interface Transitions {
    /** Entries that appeared, or whose status or try count changed. */
    entries: Set<string>;
    /** The run's own status or activity changed. */
    run: boolean;
}

export function transitionsBetween(previous: RunDetail, next: RunDetail): Transitions {
    const before = new Map(previous.entries.map((entry) => [entry.id, entry]));
    const entries = new Set<string>();

    for (const entry of next.entries) {
        const old = before.get(entry.id);

        if (!old || old.statusRaw !== entry.statusRaw || old.tries !== entry.tries) entries.add(entry.id);
    }

    // A new frontier or end node replaces the old one when the run moves on or ends.
    const nodesBefore = new Set(previous.graph.nodes.map((node) => node.id));

    for (const node of next.graph.nodes) {
        if (!nodesBefore.has(node.id)) entries.add(node.id);
    }

    return {
        entries,
        run: previous.run.status !== next.run.status || previous.run.activity !== next.run.activity,
    };
}

export const MAX_BACKOFF_MS = 60_000;

/** The wait before the next refresh after `failures` refreshes failed in a row. */
export function backoffDelay(failures: number, intervalMs: number): number {
    if (failures <= 0) return intervalMs;

    return Math.min(MAX_BACKOFF_MS, intervalMs * 2 ** failures);
}
