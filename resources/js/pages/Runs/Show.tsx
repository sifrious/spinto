import { Button, Callout, Heading, Modal, Text } from '@fluxui-dev/react';
import { ArrowLeftIcon, CircleStackIcon, ListBulletIcon, MagnifyingGlassIcon, RectangleGroupIcon } from '@fluxui-dev/react/icons';
import { Head, usePage } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import type { RunDetail, SharedProps } from '../../contracts/spinto';
import { GraphList } from '../../components/visualization/GraphList';
import { WorkflowGraph } from '../../components/visualization/WorkflowGraph';
import { ExecutionTimeline } from '../../components/workflows/ExecutionTimeline';
import { RunHeader } from '../../components/workflows/RunHeader';
import { shortId } from '../../components/workflows/format';
import { Inspector, InspectorHeading } from '../../components/workflows/inspector/Inspector';
import { RunInspector } from '../../components/workflows/inspector/RunInspector';
import { hasEnded, toneFor } from '../../components/workflows/status';
import { useMediaQuery, useNow, usePrefersReducedMotion } from '../../hooks/useBrowser';
import { useLiveRun } from '../../hooks/useLiveRun';
import { useSelection } from '../../hooks/useSelection';

/** Why the store couldn't be read: the reader's error, which the handler renders instead of a 500. */
export interface Unreadable {
    kind: 'listingUnsupported' | 'storeMissing' | 'schema' | 'invalidFilter';
    message: string;
    /** The columns a `schema` problem found missing. */
    missing: string[];
}

/** The props `src/dashboard/handlers/run.rs` renders. */
export interface RunsShowProps {
    runId: string;
    detail: RunDetail | null;
    /** A graph node ID from `?entry=`, when the run has it. */
    selected: string | null;
    /** What `?entry=` asked for when the run has no such entry. */
    unknownEntry: string | null;
    missing: 'malformed' | 'absent' | null;
    unreadable?: Unreadable | null;
    pollMs: number;
}

export default function RunsShow({ runId, detail, selected, unknownEntry, missing, unreadable = null, pollMs }: RunsShowProps) {
    const shared = usePage<SharedProps>().props;
    const base = shared.spinto?.path ?? '/spinto';
    const live = useLiveRun(detail, pollMs > 0 ? pollMs : 5000);

    if (unreadable) {
        return <UnreadableStore runId={runId} problem={unreadable} runsHref={`${base}/runs`} />;
    }

    if (missing || !detail || !live.detail) {
        return <MissingRun runId={runId} reason={missing ?? 'absent'} runsHref={`${base}/runs`} />;
    }

    return <RunPage fresh={detail} live={live} initial={selected} unknownEntry={unknownEntry} runsHref={`${base}/runs`} />;
}

function RunPage({
    fresh,
    live,
    initial,
    unknownEntry,
    runsHref,
}: {
    fresh: RunDetail;
    live: ReturnType<typeof useLiveRun>;
    initial: string | null;
    unknownEntry: string | null;
    runsHref: string;
}) {
    // The graph gets the deduplicated detail: it draws nothing that changes between identical
    // reads. Elapsed times ("so far") are as of the latest read, so the timeline and inspector get
    // every read; they re-render each second for relative times anyway, without remounting.
    const detail = live.detail!;
    const { selected, select } = useSelection(initial);
    const wide = useMediaQuery('(min-width: 1024px)', true);
    const reducedMotion = usePrefersReducedMotion();
    const unfinished = !hasEnded(fresh.run.status);
    const now = useNow(1000, unfinished || live.connection.state === 'stale');
    const [view, setView] = useState<'graph' | 'list'>('graph');
    const runTone = toneFor(detail.run.status, detail.run.activity);

    // Escape clears the selection from anywhere on the page, as it does inside the graph and timeline.
    useEffect(() => {
        const onKeyDown = (event: KeyboardEvent) => {
            const target = event.target as HTMLElement | null;

            if (event.key !== 'Escape' || selected === null || target?.closest('input, textarea, select, [role="dialog"]')) return;

            select(null);
        };

        document.addEventListener('keydown', onKeyDown);

        return () => document.removeEventListener('keydown', onKeyDown);
    }, [selected, select]);

    return (
        <main className="mx-auto w-full max-w-[1600px] px-4 py-6 sm:px-6 lg:px-8 lg:py-8" data-run={detail.run.id}>
            <Head title={`${detail.run.workflow} ${shortId(detail.run.id)}`} />

            <RunHeader
                detail={fresh}
                runsHref={runsHref}
                connection={live.connection}
                paused={live.paused}
                now={now}
                onRefresh={live.refresh}
                onInspect={(id) => select(id)}
            />

            {unknownEntry && (
                <Callout className="mt-5" variant="warning" icon={MagnifyingGlassIcon} heading="No such entry in this run" data-unknown-entry>
                    <Callout.Text>
                        The link points at <code className="font-mono">{unknownEntry}</code>, which this run hasn't recorded
                        {unfinished ? ' yet. It may still reach it.' : '.'}
                    </Callout.Text>
                </Callout>
            )}

            <div className="mt-8 grid gap-8 lg:grid-cols-[minmax(0,1fr)_24rem] xl:grid-cols-[minmax(0,1fr)_28rem]">
                <div className="min-w-0 space-y-10">
                    <section aria-labelledby="graph-heading" className="space-y-3">
                        <div className="flex flex-wrap items-end justify-between gap-3">
                            <div>
                                <Heading id="graph-heading" size="lg" level={2}>
                                    Execution
                                </Heading>
                                <Text size="sm" variant="subtle">
                                    What ran, in the order the store recorded it. Entries stacked in one column overlapped in time.
                                </Text>
                            </div>
                            <div className="flex items-center gap-1" role="group" aria-label="Show the execution as">
                                <Button size="xs" variant={view === 'graph' ? 'filled' : 'ghost'} icon={RectangleGroupIcon} aria-pressed={view === 'graph'} onClick={() => setView('graph')}>
                                    Graph
                                </Button>
                                <Button size="xs" variant={view === 'list' ? 'filled' : 'ghost'} icon={ListBulletIcon} aria-pressed={view === 'list'} onClick={() => setView('list')}>
                                    List
                                </Button>
                            </div>
                        </div>
                        {view === 'graph' ? (
                            <WorkflowGraph
                                graph={detail.graph}
                                entries={detail.entries}
                                runTone={runTone}
                                selected={selected}
                                changed={live.transitions.entries}
                                onSelect={select}
                                reducedMotion={reducedMotion}
                            />
                        ) : (
                            <GraphList graph={detail.graph} entries={detail.entries} runTone={runTone} selected={selected} onSelect={select} />
                        )}
                    </section>

                    <section aria-labelledby="timeline-heading" className="space-y-3">
                        <div>
                            <Heading id="timeline-heading" size="lg" level={2}>
                                Timeline
                            </Heading>
                            <Text size="sm" variant="subtle">
                                Every time the store recorded, oldest first. Offsets count from when the run was created; scheduled times haven't happened.
                            </Text>
                        </div>
                        <ExecutionTimeline detail={fresh} selected={selected} changed={live.transitions.entries} onSelect={select} now={now} />
                    </section>

                    {!wide && (
                        <section aria-labelledby="run-details-heading" className="space-y-4 border-t border-zinc-200 pt-8 dark:border-zinc-700">
                            <Heading id="run-details-heading" size="lg" level={2}>
                                Run details
                            </Heading>
                            <RunInspector detail={fresh} now={now} />
                        </section>
                    )}
                </div>

                {wide && (
                    <aside aria-label="Inspector" className="min-w-0">
                        <div className="sticky top-6 max-h-[calc(100dvh-3rem)] overflow-y-auto overscroll-contain rounded-xl border border-zinc-200 bg-white p-5 shadow-xs dark:border-zinc-700 dark:bg-zinc-900">
                            <Inspector detail={fresh} selected={selected} onClose={() => select(null)} now={now} />
                        </div>
                    </aside>
                )}
            </div>

            {!wide && (
                <Modal
                    flyout
                    position="bottom"
                    open={selected !== null}
                    onOpenChange={(open) => {
                        if (!open) select(null);
                    }}
                    className="max-h-[85dvh] rounded-t-2xl p-5"
                >
                    {selected !== null && (
                        <div className="space-y-6 pt-2">
                            <InspectorHeading detail={fresh} selected={selected} />
                            <Inspector detail={fresh} selected={selected} onClose={() => select(null)} now={now} bare />
                        </div>
                    )}
                </Modal>
            )}
        </main>
    );
}

const unreadableHeadings: Record<Unreadable['kind'], string> = {
    storeMissing: "The workflow store isn't configured",
    schema: 'The workflow tables are missing columns Spinto reads',
    listingUnsupported: "This workflow store can't be read here",
    invalidFilter: "Spinto can't use that request",
};

/** The store couldn't be read at all. Nothing about the run is known, so nothing about it is shown. */
function UnreadableStore({ runId, problem, runsHref }: { runId: string; problem: Unreadable; runsHref: string }) {
    return (
        <main className="mx-auto w-full max-w-3xl px-4 py-16 sm:px-6" data-unreadable={problem.kind}>
            <Head title="Workflow store unavailable" />
            <div className="space-y-6">
                <div className="space-y-2">
                    <Text size="sm" variant="subtle">
                        Run <code className="font-mono break-all">{runId}</code>
                    </Text>
                    <Heading size="xl" level={1}>
                        Spinto couldn't read the workflow store
                    </Heading>
                </div>
                <Callout variant={problem.kind === 'invalidFilter' ? 'warning' : 'danger'} icon={CircleStackIcon} heading={unreadableHeadings[problem.kind]}>
                    <Callout.Text>{problem.message}</Callout.Text>
                    {problem.missing.length > 0 && (
                        <ul className="mt-3 flex flex-wrap gap-1.5" aria-label="Missing columns">
                            {problem.missing.map((column) => (
                                <li key={column} className="rounded bg-white/70 px-1.5 py-0.5 font-mono text-xs dark:bg-black/20">
                                    {column}
                                </li>
                            ))}
                        </ul>
                    )}
                </Callout>
                <Text size="sm" variant="subtle">
                    Spinto only reads the store and changed nothing. The page will show this run once the store can be read.
                </Text>
                <Button href={runsHref} icon={ArrowLeftIcon} variant="outline" size="sm">
                    All runs
                </Button>
            </div>
        </main>
    );
}

function MissingRun({ runId, reason, runsHref }: { runId: string; reason: 'malformed' | 'absent'; runsHref: string }) {
    return (
        <main className="mx-auto w-full max-w-3xl px-4 py-16 sm:px-6" data-missing={reason}>
            <Head title="Run not found" />
            <div className="space-y-4">
                <Text size="sm" variant="subtle">
                    404
                </Text>
                <Heading size="xl" level={1}>
                    {reason === 'malformed' ? "That isn't a run ID" : 'Run not found'}
                </Heading>
                <Text>
                    {reason === 'malformed' ? (
                        <>
                            Run IDs are UUIDs, such as <code className="font-mono">01a234c7-65e3-7c96-8b40-f1ee6d1bd59e</code>. The workflow store wasn't asked.
                        </>
                    ) : (
                        <>
                            The workflow store has no run <code className="font-mono break-all">{runId}</code>. It may never have existed, or{' '}
                            <code className="font-mono">workflow:prune</code> removed it after it finished.
                        </>
                    )}
                </Text>
                <Button href={runsHref} icon={ArrowLeftIcon} variant="outline" size="sm">
                    All runs
                </Button>
            </div>
        </main>
    );
}
