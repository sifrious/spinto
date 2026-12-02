/*
 * The figures in docs/images/visualizations/, drawn by the same fields the dashboard uses. Two kinds:
 *
 * - Illustrations explain how Spinto works. They are drawn by hand, every mark says `conceptual`, and every image
 *   says "Illustration".
 * - Recordings come from real runs: the serialized run in tests/fixtures/ and the timestamps a recovery script wrote.
 *   Their marks carry the evidence class of the record they came from.
 *
 * `SPINTO_WRITE_FIGURES=1 npx vitest run resources/js/components/visualization/figures.test.tsx` writes the files; the figures test fails when a committed file no longer matches its source.
 * Not imported by the dashboard bundle.
 */
import type { RunDetail } from '../../contracts/spinto';
import attemptTree from '../../../../tests/fixtures/observations.attempt-tree.json';
import completedRun from '../../../../tests/fixtures/run-detail.completed.json';
import type { AttemptTree } from '../../contracts/observations';
import { revealInOrder, type Motion } from './core/motion';
import type { ClusterInput } from './fields/clusterLayout';
import type { LayerInput } from './fields/layerLayout';
import type { NetworkInput } from './fields/networkLayout';
import { edgeId } from './fields/networkLayout';
import type { TimelineInput } from './fields/timelineLayout';
import { attemptNetwork, tryTimeline } from './projections/observed';
import { runNetwork } from './projections/runNetwork';
import { runTimeline } from './projections/runTimeline';

export interface Figure<Input> {
    name: string;
    title: string;
    description: string;
    source: string;
    readAt: string | null;
    input: Input;
    motion?: Motion;
}

const tables = ['workflow_runs', 'workflow_steps', 'workflow_waits', 'workflow_resumes', 'workflow_attributes'];
const records = ['spinto_observations', 'spinto_worker_sightings'];
const tableRow = (index: number) => Math.round(index * 0.6 * 10) / 10;

const readerNetwork: NetworkInput = {
    nodes: [
        { id: 'app', label: 'Your application', note: 'run.step, run.wait_for', at: [0, 0.9], evidence: 'conceptual' },
        { id: 'worker', label: 'Queue worker', note: 'queue:work', at: [0, 3.1], evidence: 'conceptual' },
        ...tables.map((table, row) => ({ id: table, label: table, code: true, at: [1, tableRow(row)] as const, evidence: 'conceptual' as const })),
        ...records.map((table, row) => ({ id: table, label: table, code: true, at: [1, 3.6 + tableRow(row)] as const, evidence: 'conceptual' as const })),
        { id: 'reader', label: 'Spinto reader', note: 'reads, never writes', at: [2, 2], tone: 'accent', evidence: 'conceptual' },
        { id: 'dashboard', label: 'Dashboard', note: '/spinto', at: [3, 1.2], evidence: 'conceptual' },
        { id: 'mcp', label: 'MCP server', note: 'spinto:mcp', at: [3, 2], evidence: 'conceptual' },
        { id: 'checks', label: 'Expected behaviors', note: 'checked on read', at: [3, 2.8], evidence: 'conceptual' },
    ],
    groups: [
        { id: 'store', label: 'Workflow store', members: tables },
        { id: 'records', label: 'Spinto’s records', members: records },
        { id: 'spinto', label: 'Spinto', members: ['reader', 'dashboard', 'mcp', 'checks'] },
    ],
    edges: [
        { from: 'app', to: 'worker', label: 'dispatch' },
        { from: 'worker', to: 'store', label: 'runs steps' },
        { from: 'worker', to: 'records', label: 'observed' },
        { from: 'store', to: 'reader', tone: 'accent' },
        { from: 'records', to: 'reader', tone: 'accent' },
        { from: 'reader', to: 'dashboard' },
        { from: 'reader', to: 'mcp' },
        { from: 'reader', to: 'checks' },
    ],
};

export const reader: Figure<NetworkInput> = {
    name: 'reader',
    title: 'How Spinto reads a run',
    description: 'Your application dispatches workflow jobs and a queue worker runs them, writing the workflow tables. Spinto’s listeners in the same worker record each job attempt and worker check-in in Spinto’s own tables. The reader reads both, and never writes to the workflow tables.',
    source: 'illustration',
    readAt: null,
    input: readerNetwork,
    motion: {
        ...revealInOrder(
            ['app', 'worker', ...tables, 'store', ...records, 'records', 'reader', 'spinto', 'dashboard', 'mcp', 'checks'],
            readerNetwork.edges.map((edge) => ({ id: edgeId(edge), from: edge.from, to: edge.to })),
        ),
    },
};

/** The tools docs/mcp.md lists, workflows first, then queues, then observations. */
const tools = [
    'get_runtime_capabilities',
    'get_workflow_overview',
    'list_workflow_runs',
    'inspect_workflow_run',
    'inspect_workflow_step',
    'list_waiting_workflows',
    'list_workflow_failures',
    'list_workflow_definitions',
    'search_workflows',
    'list_queues',
    'list_failed_jobs',
    'inspect_batch',
    'list_job_history',
    'inspect_job',
    'list_queue_workers',
    'inspect_run_attempts',
];
const stores = [...tables, 'failed_jobs', 'job_batches', ...records];

export const mcp: Figure<LayerInput> = {
    name: 'mcp',
    title: 'What an agent can reach',
    description: `An agent calls one of ${tools.length} read-only MCP tools. Every tool goes through the same reader as the dashboard, and the reader only reads.`,
    source: 'illustration',
    readAt: null,
    input: {
        width: 1040,
        layers: [
            { id: 'agent', label: 'Agent', members: [{ id: 'agent:client', label: 'your agent' }] },
            { id: 'tools', label: 'MCP tools', members: tools.map((tool) => ({ id: `tool:${tool}`, label: tool })) },
            { id: 'reader', label: 'Reader', members: [{ id: 'reader:spinto', label: 'Spinto reader', tone: 'accent' }] },
            { id: 'store', label: 'Tables', members: stores.map((table) => ({ id: `table:${table}`, label: table })) },
        ],
        links: [
            ...tools.map((tool) => ({ from: 'agent:client', to: `tool:${tool}`, evidence: 'conceptual' as const })),
            ...tools.map((tool) => ({ from: `tool:${tool}`, to: 'reader:spinto', evidence: 'conceptual' as const })),
            ...stores.map((table) => ({ from: 'reader:spinto', to: `table:${table}`, evidence: 'conceptual' as const })),
        ],
    },
};

/** The worker-interruption script's timeline.log, in milliseconds after worker A started (03:23:31.876 UTC). */
const killedAt = 27_193;
const workerBAt = 33_375;
const approvalAt = 4_429;
const completedAt = 129_499;
const origin = Date.parse('2026-12-01T03:23:31.876Z');

export const recovery: Figure<TimelineInput> = {
    name: 'recovery',
    title: 'A worker killed mid-step',
    description: 'Worker A was killed with SIGKILL while it ran a step. For 6.2 seconds no worker held the run, then worker B picked it up and finished it. Times are from the recovery script’s log.',
    source: 'scripts/verify/worker-interruption.sh, timeline.log',
    readAt: '2026-12-01T03:25:41.375Z',
    input: {
        now: origin + completedAt,
        lanes: [
            { id: 'a', label: 'Worker A' },
            { id: 'b', label: 'Worker B' },
            { id: 'run', label: 'The run' },
        ],
        intervals: [
            { id: 'a:alive', lane: 'a', from: origin, to: origin + killedAt, label: 'pid 82040', tone: 'neutral', evidence: 'observed' },
            { id: 'b:alive', lane: 'b', from: origin + workerBAt, to: origin + completedAt, label: 'pid 83430', tone: 'neutral', evidence: 'observed' },
            { id: 'run:waiting', lane: 'run', from: origin, to: origin + approvalAt, tone: 'info', evidence: 'observed' },
            { id: 'run:running', lane: 'run', from: origin + approvalAt, to: origin + completedAt, label: 'running', tone: 'success', evidence: 'observed' },
        ],
        gaps: [{ id: 'gap:no-worker', from: origin + killedAt, to: origin + workerBAt, label: 'no worker, 6.2 s' }],
        markers: [
            { id: 'mark:approval', at: origin + approvalAt, label: 'approval delivered', evidence: 'observed' },
            { id: 'mark:kill', at: origin + killedAt, label: 'SIGKILL worker A', tone: 'danger', evidence: 'observed' },
            { id: 'mark:done', at: origin + completedAt, label: 'run completed', evidence: 'observed' },
        ],
        width: 960,
    },
};

const detail = completedRun as unknown as RunDetail;

export const onboardingGraph: Figure<NetworkInput> = {
    name: 'onboarding-graph',
    title: 'customers.onboard, completed',
    description: 'A real run of the example application: validation, two steps at once, an approval wait, a step that took three tries, a sleep, and the welcome email.',
    source: `run ${detail.run.id}`,
    readAt: detail.run.provenance.readAt,
    input: runNetwork(detail),
};

export const onboardingTimeline: Figure<TimelineInput> = {
    name: 'onboarding-timeline',
    title: 'customers.onboard, recorded times',
    description: 'The same run, each entry from when it was reached to when it finished.',
    source: `run ${detail.run.id}`,
    readAt: detail.run.provenance.readAt,
    input: runTimeline(detail, Date.parse(detail.run.lastActivityAt)),
};

const observed = attemptTree as unknown as AttemptTree;

export const attempts: Figure<NetworkInput> = {
    name: 'attempts',
    title: 'A worker killed mid-step, as Spinto observed it',
    description:
        'Each job attempt of one run, the advance inside it and the step tries inside that. The fourth attempt’s worker was killed while it built the welcome pack, so its outcome is unknown. The next attempt built it again, and that try reports attempt 1 too.',
    source: `run ${observed.runId}`,
    readAt: observed.provenance.readAt,
    input: attemptNetwork(observed),
};

export const tries: Figure<TimelineInput> = {
    name: 'tries',
    title: 'Every try of the same run, in time',
    description: 'Each observed step try from its start to its end. The try cut short has no observed end, so it is marked where it started.',
    source: `run ${observed.runId}`,
    readAt: observed.provenance.readAt,
    input: tryTimeline(observed),
};

/** Illustration only: a made-up spread of runs, to show what the runs-by-status view looks like. */
export const statusIllustration: Figure<ClusterInput> = {
    name: 'runs-by-status',
    title: 'Runs by status',
    description: 'An illustration of the runs-by-status view: each dot is a run, gathered by its status now.',
    source: 'illustration',
    readAt: null,
    input: {
        clusters: [
            ['running', 'Running', 'info', 6],
            ['waiting', 'Waiting', 'info', 11],
            ['completed', 'Completed', 'success', 64],
            ['failed', 'Failed', 'danger', 5],
        ].map(([id, label, tone, count]) => ({
            id: `status:${id}`,
            label: label as string,
            note: `${count} runs`,
            tone: tone as 'info' | 'success' | 'danger',
            evidence: 'conceptual' as const,
            members: Array.from({ length: count as number }, (_, index) => ({ id: `${id}-${index}`, label: `run ${index + 1}` })),
        })),
    },
};
