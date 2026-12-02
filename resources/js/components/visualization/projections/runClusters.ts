import type { RunStatus, RunSummary, Tone } from '../../../contracts/spinto';
import type { Cluster, ClusterInput } from '../fields/clusterLayout';

const statusOrder: RunStatus[] = ['running', 'waiting', 'pending', 'completed', 'failed', 'cancelled', 'unrecognized'];
const statusTone: Record<RunStatus, Tone> = { running: 'info', waiting: 'info', pending: 'neutral', completed: 'success', failed: 'danger', cancelled: 'neutral', unrecognized: 'neutral' };
const statusLabel: Record<RunStatus, string> = { running: 'Running', waiting: 'Waiting', pending: 'Pending', completed: 'Completed', failed: 'Failed', cancelled: 'Cancelled', unrecognized: 'Unrecognized' };

/** Members oldest first, so a newer run joins the outside; past `limit`, only the newest are drawn and the note says so. */
function members(runs: RunSummary[], limit: number) {
    const sorted = [...runs].sort((a, b) => Date.parse(a.createdAt) - Date.parse(b.createdAt) || a.id.localeCompare(b.id));
    const kept = sorted.slice(Math.max(0, sorted.length - limit));

    return { members: kept.map((run) => ({ id: run.id, label: `${run.workflow} ${run.id.slice(0, 8)}, ${run.status}` })), dropped: sorted.length - kept.length };
}

const countNote = (shown: number, dropped: number, noun: string) => (dropped > 0 ? `${shown} newest of ${shown + dropped} ${noun}` : `${shown} ${shown === 1 ? noun.replace(/s$/, '') : noun}`);

/**
 * The given runs gathered by status. Only the statuses present get a cluster. Nothing joins the clusters: the store
 * keeps each run's status now, not the path it took to get there.
 */
export function statusClusters(runs: RunSummary[], { limit = 120 } = {}): ClusterInput {
    const clusters: Cluster[] = [];

    for (const status of statusOrder) {
        const group = runs.filter((run) => run.status === status);

        if (group.length === 0) continue;

        const { members: kept, dropped } = members(group, limit);
        clusters.push({ id: `status:${status}`, label: statusLabel[status], note: countNote(kept.length, dropped, 'runs'), tone: statusTone[status], evidence: 'recorded', members: kept });
    }

    return { clusters };
}

/**
 * Failed runs gathered by the entry they failed at and the first line of their error, largest group first. Error lines
 * are already redacted by the server, so a group's label never shows more than the runs page would.
 */
export function failureClusters(runs: RunSummary[], { limit = 120 } = {}): ClusterInput {
    const groups = new Map<string, RunSummary[]>();

    for (const run of runs) {
        if (run.status !== 'failed') continue;

        const entry = run.currentEntry.state === 'value' ? run.currentEntry.value.name : 'no entry recorded';
        const line = run.failure.state === 'value' ? run.failure.value.firstLine : 'no error recorded';
        const key = `${run.workflow}\u0000${entry}\u0000${line}`;

        groups.set(key, [...(groups.get(key) ?? []), run]);
    }

    const clusters = [...groups.entries()]
        .sort(([ka, a], [kb, b]) => b.length - a.length || ka.localeCompare(kb))
        .map(([key, group]): Cluster => {
            const [workflow, entry, line] = key.split('\u0000') as [string, string, string];
            const { members: kept, dropped } = members(group, limit);
            const short = line.length > 42 ? `${line.slice(0, 41)}…` : line;

            return { id: `failure:${key}`, label: `${workflow} · ${entry}`, note: `${countNote(kept.length, dropped, 'runs')}: ${short}`, tone: 'danger', evidence: 'recorded', members: kept };
        });

    return { clusters };
}
