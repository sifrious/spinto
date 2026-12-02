import type { GraphEdge, GraphNode, RunDetail } from '../../../contracts/spinto';
import completed from '../../../../../tests/fixtures/run-detail.completed.json';
import waiting from '../../../../../tests/fixtures/run-detail.waiting.json';

/**
 * The shared fixtures, typed as the contract. Each call returns a fresh copy, so a test may change
 * it freely. Fixtures prove presentation only, never runtime compatibility.
 */
export function completedRun(): RunDetail {
    return structuredClone(completed) as unknown as RunDetail;
}

export function waitingRun(): RunDetail {
    return structuredClone(waiting) as unknown as RunDetail;
}

/**
 * The completed fixture rewound to the moment the first provisioning try failed: the step is
 * pending with its error, and the runtime will try again at `wake_at`. Matches the stored rows of
 * a real run at that moment (status pending, tries 1, error and wake_at set, no finished_at).
 */
export function retryingRun(): RunDetail {
    const detail = completedRun();
    const readAt = '2026-12-02T03:23:38.981Z';
    const retryAt = '2026-12-02T03:23:43.784267Z';
    const keep = detail.entries.slice(0, 6);
    const provision = keep[5]!;

    provision.status = 'pending';
    provision.statusRaw = 'pending';
    provision.tries = 1;
    provision.finishedAt = { state: 'notYet' };
    provision.wakeAt = { state: 'value', value: retryAt };
    provision.output = { state: 'notYet' };
    provision.durationMs = { state: 'notYet' };
    provision.error = {
        state: 'value',
        value: {
            message: 'the provisioning API answered 503 (controlled failure 1 of 2)',
            firstLine: 'the provisioning API answered 503 (controlled failure 1 of 2)',
        },
    };
    provision.attempts = [
        {
            number: 1,
            outcome: 'failedWillRetry',
            error: provision.error,
            finishedAt: { state: 'unsupported', reason: "The runtime doesn't record when a failed try ended." },
            retryAt: { state: 'value', value: retryAt },
            source: 'fixture',
        },
    ];

    detail.entries = keep;
    detail.run = {
        ...detail.run,
        status: 'waiting',
        statusRaw: 'waiting',
        activity: 'retryScheduled',
        finishedAt: { state: 'notYet' },
        wakeAt: { state: 'value', value: retryAt },
        lastActivityAt: '2026-12-02T03:23:38.780832Z',
        durationMs: 6274,
        durationIsFinal: false,
        currentEntry: {
            state: 'value',
            value: { id: provision.id, index: provision.index, kind: 'step', name: provision.name, status: 'pending' },
        },
        tries: { state: 'value', value: 1 },
        attributes: { ...detail.run.attributes, phase: 'provisioning' },
        provenance: { ...detail.run.provenance, readAt },
    };
    detail.output = { state: 'notYet' };
    detail.timeline = [
        ...detail.timeline.filter((event) => event.seq <= 11),
        {
            seq: 12,
            at: retryAt,
            kind: 'scheduled',
            entryId: provision.id,
            label: 'Retry provision workspace',
            detail: 'Try 2',
            source: 'fixture',
            field: 'workflow_steps.wake_at',
        },
    ];
    const frontier: GraphNode = {
        id: 'run:frontier',
        entryIndex: null,
        kind: 'frontier',
        label: 'Retry scheduled — next step unknown',
        status: null,
        column: 6,
        lane: 0,
    };
    const later = ['step:build welcome pack', 'sleep:cooling-off period', 'step:send welcome email', 'run:end'];
    const intoFrontier: GraphEdge = { from: provision.id, to: 'run:frontier', kind: 'observedSequence' };

    detail.graph = {
        nodes: [...detail.graph.nodes.filter((node) => node.column <= 5), frontier].map((node) =>
            node.id === provision.id ? { ...node, status: 'pending' } : node,
        ),
        edges: [...detail.graph.edges.filter((edge) => !later.includes(edge.to)), intoFrontier],
        frontier: { kind: 'suspended', label: 'Suspended' },
    };

    return detail;
}
