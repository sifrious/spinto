import type { RunDetail } from '../../../contracts/spinto';
import completed from '../../../../../tests/fixtures/run-detail.completed.json';
import failed from '../../../../../tests/fixtures/run-detail.failed.json';
import retrying from '../../../../../tests/fixtures/run-detail.retrying.json';
import waiting from '../../../../../tests/fixtures/run-detail.waiting.json';
import checked from '../../../../../tests/fixtures/checks.completed.json';
import interrupted from '../../../../../tests/fixtures/checks.interrupted.json';

/**
 * The shared fixtures, typed as the contract: the reader's output for real runs of the onboarding
 * example. Each call returns a fresh copy, so a test may change it freely. Fixtures prove
 * presentation only, never runtime compatibility.
 */
const copy = (fixture: unknown) => structuredClone(fixture) as RunDetail;

/** `seconds` into a run, as the store writes times. Recorded runs are recorded again, so tests don't name their dates. */
export const into = (detail: RunDetail, seconds: number): string => new Date(Date.parse(detail.run.createdAt) + seconds * 1000).toISOString();

export const completedRun = (): RunDetail => copy(completed);

/**
 * The completed run, hand-edited as if its first three entries were past what Spinto reads of a journal. Its provenance
 * says `fixture`: it shows how the page draws a cut journal, and proves nothing about the reader.
 */
export function cutRun(): RunDetail {
    const detail = completedRun();
    const unread = detail.entries.splice(0, 3);
    const gone = new Set(unread.map((entry) => entry.id));
    const unreadLabel = "3 earlier entries weren't read";
    const reason = `Spinto reads a run's newest 6 entries. ${unreadLabel}.`;

    detail.run.provenance.source = 'fixture';
    detail.timeline = detail.timeline.filter((event) => event.entryId === null || !gone.has(event.entryId));
    detail.timeline.splice(1, 0, { ...detail.timeline[0]!, seq: 1, kind: 'gap', label: unreadLabel, detail: "The journal is longer than Spinto reads, so what these entries did isn't on this timeline." });

    const kept = detail.graph.nodes.filter((node) => !gone.has(node.id));
    const first = Math.min(...kept.filter((node) => node.entryIndex !== null).map((node) => node.column));

    detail.graph.nodes = [
        { ...kept[0]!, column: 0 },
        { id: 'run:unread', entryIndex: null, kind: 'frontier', label: unreadLabel, status: null, column: 1, lane: 0 },
        ...kept.slice(1).map((node) => ({ ...node, column: node.column - first + 2, lane: node.id === 'step:reserve subdomain' ? 0 : node.lane })),
    ];
    detail.graph.edges = [
        { from: 'run:start', to: 'run:unread', kind: 'observedSequence' },
        { from: 'run:unread', to: detail.entries[0]!.id, kind: 'observedSequence' },
        ...detail.graph.edges.filter((edge) => edge.from !== 'run:start' && !gone.has(edge.from) && !gone.has(edge.to)),
    ];
    detail.facts.evidence = {
        completeness: 'partial',
        gaps: [{ kind: 'readLimit', completeness: 'partial', detail: `Journal entries: ${reason}`, source: 'workflowStore' }],
        bounds: detail.facts.evidence.bounds.map((bound) =>
            bound.id === 'journal' ? { ...bound, completeness: 'partial', limit: 6, returned: 6, nextCursor: 'v1.example', window: 'the newest entries', reason } : bound,
        ),
    };

    detail.graph.frontier.label = "Completed. The graph shows the newest 6 of the run's 9 entries; the ones before them aren't in it.";
    detail.facts.reconciliation = { outcome: 'blocked', detail: "Spinto didn't ask the runtime: `laravel::workflow::find` returns a run's whole journal at once, and this one has 9 entries, more than the 6 Spinto reads." };
    detail.evidence = detail.evidence.map((check) => (check.id === 'runtime-agreement' ? { ...check, ...detail.facts.reconciliation } : check));

    return detail;
}

export const waitingRun = (): RunDetail => copy(waiting);

/** The completed run, read earlier: its first provisioning try has failed and the next is scheduled. */
export const retryingRun = (): RunDetail => copy(retrying);

export const failedRun = (): RunDetail => copy(failed);

/** A real completed run with the onboarding example's expected behaviors: one fails, one is blocked. */
export const checkedRun = (): RunDetail => copy(checked);

/**
 * The same run, hand-edited so Spinto observed an interrupted try of `build welcome pack`. Its provenance says
 * `fixture`: it shows how the page draws an interrupted try, and proves nothing about the runtime.
 */
export const interruptedRun = (): RunDetail => copy(interrupted);
