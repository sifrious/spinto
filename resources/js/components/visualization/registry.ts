import type { EvidenceClass } from './core/evidence';
import type { CueEffect } from './core/motion';

/**
 * Every view Spinto can draw, described in one machine-readable list: what records it reads, what it is for, what it
 * must not be used for, which evidence classes and motions it uses, how a reader interacts with it, which formats it
 * exports to, and how much it draws before it asks for a filter. Agents and contributors pick from this list before
 * adding a view, and the tests hold every implemented entry to what it claims.
 *
 * A view is a projection of records Spinto already reads. None of them stores anything. A view that would need a
 * record Spinto doesn't keep is listed with `status: 'deferred'` and the record it waits for in `waitsFor`.
 */

export type Family = 'process' | 'temporal' | 'relational' | 'matrix' | 'comparison';
export type DataShape = 'dag' | 'graph' | 'interval' | 'sequence' | 'category' | 'matrix';
export type Intent = 'inspect' | 'replay' | 'diagnose' | 'monitor' | 'verify' | 'compare' | 'summarize' | 'explain';
export type Interaction = 'select' | 'inspect' | 'scrub' | 'step' | 'play' | 'pause' | 'export';
export type Format = 'page' | 'svg' | 'png';
export type Component = 'WorkflowGraph' | 'NetworkField' | 'ClusterField' | 'LayerField' | 'TimelineField' | 'MatrixField' | 'ReplayView';

export interface ViewDefinition {
    id: string;
    version: number;
    name: string;
    family: Family;
    status: 'implemented' | 'deferred';
    component: Component;
    /** The pure function in `projections/` that builds the component's input, if any. */
    projection: string | null;
    /** The `spinto.v1` records it reads. */
    reads: string[];
    shape: DataShape;
    intents: Intent[];
    /** Uses that would make the view say something its records don't. */
    avoid: string[];
    evidence: EvidenceClass[];
    motion: CueEffect[];
    interactions: Interaction[];
    formats: Format[];
    /** The most marks it draws before it shows an issue and asks for a filter. */
    limit: number;
    /** SPEC.md requirements it serves. */
    requirements: string[];
    /** For a deferred view: the record or decision it waits for. */
    waitsFor?: string;
}

export const REGISTRY_VERSION = 1;

export const views: ViewDefinition[] = [
    {
        id: 'run.graph',
        version: 1,
        name: 'Execution graph',
        family: 'process',
        status: 'implemented',
        component: 'WorkflowGraph',
        projection: null,
        reads: ['RunDetail.graph', 'RunDetail.entries'],
        shape: 'dag',
        intents: ['inspect', 'monitor', 'diagnose'],
        avoid: ['Showing steps the run hasn’t reached: the frontier says the next step is unknown.'],
        evidence: ['recorded', 'unknown'],
        motion: ['emphasise'],
        interactions: ['select', 'inspect'],
        formats: ['page'],
        limit: 120,
        requirements: ['R11', 'R12', 'R13'],
    },
    {
        id: 'run.replay',
        version: 1,
        name: 'Run replay',
        family: 'temporal',
        status: 'implemented',
        component: 'ReplayView',
        projection: 'replay.frameAt',
        reads: ['RunDetail.timeline', 'RunDetail.graph', 'RunDetail.entries'],
        shape: 'sequence',
        intents: ['replay', 'diagnose', 'explain'],
        avoid: ['Showing when each try ran: the store keeps the count and the last error, not the times.', 'Hiding the speed: it is always on screen.'],
        evidence: ['recorded', 'unknown'],
        motion: ['reveal', 'emphasise'],
        interactions: ['play', 'pause', 'step', 'scrub', 'select'],
        formats: ['page', 'svg'],
        limit: 120,
        requirements: ['R90', 'R91'],
    },
    {
        id: 'run.timeline',
        version: 1,
        name: 'Recorded times',
        family: 'temporal',
        status: 'implemented',
        component: 'TimelineField',
        projection: 'runTimeline',
        reads: ['RunDetail.entries', 'RunDetail.timeline'],
        shape: 'interval',
        intents: ['inspect', 'diagnose'],
        avoid: ['Joining across a gap nobody recorded.'],
        evidence: ['recorded', 'observed', 'scheduled', 'notRecorded'],
        motion: ['reveal'],
        interactions: ['select', 'scrub', 'export'],
        formats: ['page', 'svg', 'png'],
        limit: 60,
        requirements: ['R11', 'R15', 'R19', 'R82'],
    },
    {
        id: 'workflow.shape',
        version: 1,
        name: 'Observed shape',
        family: 'relational',
        status: 'implemented',
        component: 'NetworkField',
        projection: 'workflowShape',
        reads: ['RunDetail[] of one workflow'],
        shape: 'graph',
        intents: ['summarize', 'diagnose'],
        avoid: ['Calling it the workflow’s definition: it shows only paths runs took.', 'Drawing branches no run has taken.'],
        evidence: ['derived'],
        motion: ['reveal', 'trace'],
        interactions: ['select', 'export'],
        formats: ['page', 'svg', 'png'],
        limit: 120,
        requirements: ['R16', 'R92'],
    },
    {
        id: 'run.diff',
        version: 1,
        name: 'Two runs compared',
        family: 'comparison',
        status: 'implemented',
        component: 'NetworkField',
        projection: 'runDiff',
        reads: ['RunDetail ×2 of one workflow'],
        shape: 'graph',
        intents: ['compare', 'diagnose'],
        avoid: ['Matching entries by anything but their id.'],
        evidence: ['derived'],
        motion: [],
        interactions: ['select', 'export'],
        formats: ['page', 'svg', 'png'],
        limit: 120,
        requirements: ['R93'],
    },
    {
        id: 'runs.byStatus',
        version: 1,
        name: 'Runs by status',
        family: 'relational',
        status: 'implemented',
        component: 'ClusterField',
        projection: 'statusClusters',
        reads: ['RunSummary[]'],
        shape: 'category',
        intents: ['summarize', 'monitor'],
        avoid: ['Joining the clusters with transitions: the store keeps each run’s status now, not its path.'],
        evidence: ['recorded'],
        motion: ['reveal', 'emphasise'],
        interactions: ['select', 'export'],
        formats: ['page', 'svg', 'png'],
        limit: 600,
        requirements: ['R10', 'R94'],
    },
    {
        id: 'runs.failureGroups',
        version: 1,
        name: 'Failures by cause',
        family: 'relational',
        status: 'implemented',
        component: 'ClusterField',
        projection: 'failureClusters',
        reads: ['RunSummary[] with status failed'],
        shape: 'category',
        intents: ['diagnose', 'summarize'],
        avoid: ['Grouping on anything but the entry and the redacted first error line.'],
        evidence: ['recorded'],
        motion: ['reveal'],
        interactions: ['select', 'export'],
        formats: ['page', 'svg', 'png'],
        limit: 600,
        requirements: ['R10', 'R94'],
    },
    {
        id: 'checks.matrix',
        version: 1,
        name: 'Behaviors across runs',
        family: 'matrix',
        status: 'implemented',
        component: 'MatrixField',
        projection: 'checkMatrix',
        reads: ['RunDetail[].evidence'],
        shape: 'matrix',
        intents: ['verify', 'compare'],
        avoid: ['Showing a run without a result as passing.', 'Folding a check’s outcome into the run’s status.'],
        evidence: ['derived'],
        motion: [],
        interactions: ['inspect'],
        formats: ['page'],
        limit: 200,
        requirements: ['R40', 'R41', 'R95'],
    },
    {
        id: 'run.attempts',
        version: 1,
        name: 'Job attempts, advances and step tries',
        family: 'relational',
        status: 'implemented',
        component: 'NetworkField',
        projection: 'attemptNetwork',
        reads: ['AttemptTree'],
        shape: 'dag',
        intents: ['diagnose', 'inspect'],
        avoid: ['Linking an attempt to a try unless an observation recorded the link.', 'Naming a try by its entry and attempt number: a rerun of a try cut short reports the same attempt number.'],
        evidence: ['observed', 'scheduled', 'unknown'],
        motion: ['reveal'],
        interactions: ['select', 'export'],
        formats: ['page', 'svg', 'png'],
        limit: 120,
        requirements: ['R25', 'R32'],
    },
    {
        id: 'run.tries',
        version: 1,
        name: 'Every try, in time',
        family: 'temporal',
        status: 'implemented',
        component: 'TimelineField',
        projection: 'tryTimeline',
        reads: ['AttemptTree'],
        shape: 'interval',
        intents: ['diagnose', 'replay'],
        avoid: ['Drawing a bar for a try whose end wasn’t observed.'],
        evidence: ['observed', 'notRecorded'],
        motion: ['reveal'],
        interactions: ['select', 'scrub', 'export'],
        formats: ['page', 'svg', 'png'],
        limit: 60,
        requirements: ['R18', 'R19'],
    },
    {
        id: 'workers.timeline',
        version: 1,
        name: 'Workers over time',
        family: 'temporal',
        status: 'implemented',
        component: 'TimelineField',
        projection: 'workerTimeline',
        reads: ['Workers'],
        shape: 'interval',
        intents: ['monitor', 'diagnose'],
        avoid: ['Showing a worker as running after it missed its check-ins.', 'Placing job attempts on a worker: the observations don’t say which worker ran them.'],
        evidence: ['observed', 'scheduled', 'derived'],
        motion: [],
        interactions: ['select', 'scrub', 'export'],
        formats: ['page', 'svg', 'png'],
        limit: 60,
        requirements: ['R26'],
    },
];

export const implemented = () => views.filter((view) => view.status === 'implemented');

/** Views that suit an intent and read a given record, best fits first: fewer things to avoid, then fewer marks. */
export function viewsFor(intent: Intent, reading: string): ViewDefinition[] {
    return implemented()
        .filter((view) => view.intents.includes(intent) && view.reads.some((record) => record.startsWith(reading)))
        .sort((a, b) => a.avoid.length - b.avoid.length || a.limit - b.limit);
}
