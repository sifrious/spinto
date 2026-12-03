import { Button, Callout, Heading, Modal, Text } from '../../kit';
import { ArrowLeftIcon, ListBulletIcon, MagnifyingGlassIcon, PlayCircleIcon, RectangleGroupIcon } from '../../kit/icons';
import { Head, usePage } from '@inertiajs/react';
import { useEffect, useMemo, useState } from 'react';
import type { AttemptTree, RunDetail, SharedProps } from '../../contracts/spinto';
import { ReadErrorCallout, type Outcome, type ReadError } from '../../components/admin';
import { ExportControl } from '../../components/export/ExportControl';
import { jobHref } from '../../components/jobs/links';
import { AttemptWaterfall } from '../../components/traces/AttemptWaterfall';
import { ClockInterval, ConnectionStatus, shorten, toneFor, useNow } from '../../components/ui';
import { GraphList } from '../../components/visualization/GraphList';
import { WorkflowGraph } from '../../components/visualization/WorkflowGraph';
import { ImageMenu } from '../../components/visualization/export/ImageMenu';
import { attemptTreeImage, graphImage, timelineImage } from '../../components/visualization/export/images';
import { ExecutionTimeline } from '../../components/workflows/ExecutionTimeline';
import { AsRead, ReplayControls } from '../../components/workflows/ReplayControls';
import { RunHeader } from '../../components/workflows/RunHeader';
import { Inspector, InspectorHeading } from '../../components/workflows/inspector/Inspector';
import { RunInspector } from '../../components/workflows/inspector/RunInspector';
import { runAt, replaySpan } from '../../components/workflows/replay';
import { hasEnded, isCut } from '../../components/workflows/status';
import { useMediaQuery, usePrefersReducedMotion } from '../../hooks/useBrowser';
import { useLiveRun, type LiveRun } from '../../hooks/useLiveRun';
import { useSelection } from '../../hooks/useSelection';

/** The props `src/dashboard/handlers/run.rs` renders. */
export interface RunsShowProps {
    runId: string;
    detail: RunDetail | null;
    /** A graph node ID from `?entry=`, when the run has it. */
    selected: string | null;
    /** What `?entry=` asked for when the run has no such entry. */
    unknownEntry: string | null;
    missing: 'malformed' | 'absent' | null;
    /** Why the store couldn't be read, when it couldn't. */
    unreadable?: ReadError | null;
    /** The run's job attempts, advances and step tries as Spinto observed them; `null` when the run is gone. */
    attempts?: Outcome<AttemptTree | null>;
    pollMs: number;
}

// A replay draws no change flashes: every moment it moves to is already recorded.
const unchanged: ReadonlySet<string> = new Set();

export default function RunsShow({ runId, detail, selected, unknownEntry, missing, unreadable = null, attempts, pollMs }: RunsShowProps) {
    const shared = usePage<SharedProps>().props;
    const base = shared.spinto?.path ?? '/spinto';
    const intervalMs = pollMs > 0 ? pollMs : 5000;
    const live = useLiveRun(detail, intervalMs);

    if (unreadable) {
        return <UnreadableStore runId={runId} problem={unreadable} runsHref={`${base}/runs`} />;
    }

    if (missing || !detail || !live.detail) {
        return <MissingRun runId={runId} reason={missing ?? 'absent'} runsHref={`${base}/runs`} />;
    }

    // Countdowns and elapsed times tick every second while the run can still change, or while the page waits to retry.
    const ticking = !hasEnded(detail.run.status) || live.connection.state === 'stale';

    return (
        <ClockInterval value={ticking ? 1000 : 10_000}>
            <RunPage
                fresh={detail}
                live={live}
                intervalMs={intervalMs}
                initial={selected}
                unknownEntry={unknownEntry}
                runsHref={`${base}/runs`}
                attempts={attempts}
                base={base}
            />
        </ClockInterval>
    );
}

function RunPage({
    fresh,
    live,
    intervalMs,
    initial,
    unknownEntry,
    runsHref,
    attempts,
    base,
}: {
    fresh: RunDetail;
    live: LiveRun;
    intervalMs: number;
    initial: string | null;
    unknownEntry: string | null;
    runsHref: string;
    attempts: Outcome<AttemptTree | null> | undefined;
    base: string;
}) {
    // The graph gets the deduplicated detail: it draws nothing that changes between identical
    // reads. Elapsed times ("so far") are as of the latest read, so the timeline and inspector get
    // every read; they re-render each second for relative times anyway, without remounting.
    const detail = live.detail!;
    const { selected, select } = useSelection(initial);
    const wide = useMediaQuery('(min-width: 1024px)', true);
    const reducedMotion = usePrefersReducedMotion();
    const unfinished = !hasEnded(fresh.run.status);
    const now = useNow();
    const [view, setView] = useState<'graph' | 'list'>('graph');
    // The moment a replay shows, or `null` for the run as read. The graph and timeline draw the run as it stood then.
    const [replayAt, setReplayAt] = useState<number | null>(null);
    const replayed = useMemo(() => (replayAt === null ? null : runAt(detail, replayAt)), [detail, replayAt]);
    const drawn = replayed ?? detail;
    const runTone = toneFor(drawn.run.status);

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
        <div className="w-full" data-run={detail.run.id}>
            <Head title={`${detail.run.workflow} ${shorten(detail.run.id)}`} />

            <RunHeader
                detail={fresh}
                runsHref={runsHref}
                connection={
                    <div className="flex flex-wrap items-center gap-3">
                        {replayed && <AsRead />}
                        <ExportControl kind="run" runId={detail.run.id} noun="this run" />
                        <RunConnection live={live} readAt={fresh.run.provenance.readAt} intervalMs={intervalMs} />
                    </div>
                }
                onInspect={(id) => select(id)}
            />

            {unknownEntry && (
                <Callout
                    className="mt-5"
                    variant="warning"
                    icon={MagnifyingGlassIcon}
                    heading={isCut(fresh) ? 'That entry isn’t one Spinto read' : 'No such entry in this run'}
                    data-unknown-entry
                >
                    <Callout.Text>
                        The link points at <code className="font-mono">{unknownEntry}</code>, which{' '}
                        {isCut(fresh) ? 'may be one of the earlier entries Spinto didn’t read.' : `this run hasn't recorded${unfinished ? ' yet. It may still reach it.' : '.'}`}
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
                                <Text size="sm" className="text-zinc-500 dark:text-zinc-400">
                                    What ran, in the order the store recorded it. Entries stacked in one column overlapped in time.
                                </Text>
                            </div>
                            <div className="flex items-center gap-3">
                                <ImageMenu what="graph" label="execution graph" image={() => graphImage(detail)} down={() => graphImage(detail, 'down')} />
                                <Button
                                    size="xs"
                                    variant={replayed ? 'filled' : 'ghost'}
                                    icon={PlayCircleIcon}
                                    aria-pressed={replayed !== null}
                                    onClick={() => setReplayAt(replayed ? null : replaySpan(detail).start)}
                                >
                                    Replay
                                </Button>
                                <div className="flex items-center gap-1" role="group" aria-label="Show the execution as">
                                    <Button size="xs" variant={view === 'graph' ? 'filled' : 'ghost'} icon={RectangleGroupIcon} aria-pressed={view === 'graph'} onClick={() => setView('graph')}>
                                        Graph
                                    </Button>
                                    <Button size="xs" variant={view === 'list' ? 'filled' : 'ghost'} icon={ListBulletIcon} aria-pressed={view === 'list'} onClick={() => setView('list')}>
                                        List
                                    </Button>
                                </div>
                            </div>
                        </div>
                        {replayAt !== null && <ReplayControls detail={detail} at={replayAt} onMove={setReplayAt} reducedMotion={reducedMotion} />}
                        {view === 'graph' ? (
                            <WorkflowGraph
                                graph={drawn.graph}
                                entries={drawn.entries}
                                runTone={runTone}
                                selected={selected}
                                changed={replayed ? unchanged : live.transitions.entries}
                                onSelect={select}
                                reducedMotion={reducedMotion}
                            />
                        ) : (
                            <GraphList graph={drawn.graph} entries={drawn.entries} selected={selected} onSelect={select} />
                        )}
                    </section>

                    <section aria-labelledby="timeline-heading" className="space-y-3">
                        <div className="flex flex-wrap items-end justify-between gap-3">
                            <div>
                                <Heading id="timeline-heading" size="lg" level={2}>
                                    Timeline
                                </Heading>
                                <Text size="sm" className="text-zinc-500 dark:text-zinc-400">
                                    {replayed
                                        ? 'Every time the store recorded up to the replayed moment, oldest first.'
                                        : `Every time the store recorded${isCut(fresh) ? ' for the entries Spinto read' : ''}, oldest first. Offsets count from when the run was created; scheduled times haven't happened.`}
                                </Text>
                            </div>
                            <ImageMenu what="timeline" label="timeline" image={() => timelineImage(fresh, Date.now())} />
                        </div>
                        {replayed ? (
                            <ExecutionTimeline detail={replayed} selected={selected} changed={unchanged} onSelect={select} now={Date.parse(replayed.run.provenance.readAt)} />
                        ) : (
                            <ExecutionTimeline detail={fresh} selected={selected} changed={live.transitions.entries} onSelect={select} now={now} />
                        )}
                    </section>

                    {attempts && (
                        <section aria-labelledby="attempts-heading" className="space-y-3">
                            <div className="flex flex-wrap items-end justify-between gap-3">
                                <div>
                                    <Heading id="attempts-heading" size="lg" level={2}>
                                        Job attempts
                                    </Heading>
                                    <Text size="sm" className="text-zinc-500 dark:text-zinc-400">
                                        The queue jobs that advanced this run, as Spinto’s observer saw them: each attempt, the advance it ran, and the step tries
                                        inside it. Select a step try to inspect its entry, or a job to see its history.
                                    </Text>
                                    {replayed && (
                                        <div className="mt-2">
                                            <AsRead />
                                        </div>
                                    )}
                                </div>
                                {attempts.state === 'ok' && attempts.value && (
                                    <ImageMenu what="attempts" label="attempt tree" image={() => attemptTreeImage(attempts.value!, fresh.run)} />
                                )}
                            </div>
                            {attempts.state === 'error' ? (
                                <ReadErrorCallout error={attempts.error} />
                            ) : (
                                attempts.value && (
                                    <AttemptWaterfall
                                        tree={attempts.value}
                                        readAt={attempts.value.provenance.readAt}
                                        selected={selected}
                                        onSelect={select}
                                        jobHref={(job) => jobHref(base, job)}
                                    />
                                )
                            )}
                        </section>
                    )}

                    {!wide && (
                        <section aria-labelledby="run-details-heading" className="space-y-4 border-t border-zinc-200 pt-8 dark:border-zinc-700">
                            <Heading id="run-details-heading" size="lg" level={2}>
                                Run details
                            </Heading>
                            {replayed && <AsRead />}
                            <RunInspector detail={fresh} now={now} />
                        </section>
                    )}
                </div>

                {wide && (
                    <aside aria-label="Inspector" className="min-w-0">
                        <div className="sticky top-6 max-h-[calc(100dvh-3rem)] overflow-y-auto overscroll-contain rounded-xl border border-zinc-200 bg-white p-5 shadow-xs dark:border-zinc-700 dark:bg-zinc-900">
                            {replayed && (
                                <div className="mb-3">
                                    <AsRead />
                                </div>
                            )}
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
                    aria-label="Inspector"
                    className="max-h-[85dvh] rounded-t-2xl p-5"
                >
                    {selected !== null && (
                        <div className="space-y-6 pt-2">
                            {replayed && <AsRead />}
                            <InspectorHeading detail={fresh} selected={selected} />
                            <Inspector detail={fresh} selected={selected} onClose={() => select(null)} now={now} bare />
                        </div>
                    )}
                </Modal>
            )}
        </div>
    );
}

/** The store couldn't be read at all. Nothing about the run is known, so nothing about it is shown. */
/** The run page's live state in the design system's words: a hidden tab pauses polling, and a refused read names the status. */
function RunConnection({ live, readAt, intervalMs }: { live: LiveRun; readAt: string; intervalMs: number }) {
    const { connection } = live;
    const checkedAt = 'checkedAt' in connection && connection.checkedAt !== null ? connection.checkedAt : Date.parse(readAt);

    return (
        <ConnectionStatus
            state={connection.state === 'live' ? (live.paused ? 'paused' : 'fresh') : connection.state}
            updatedAt={checkedAt}
            intervalSeconds={intervalMs / 1000}
            reason={connection.state === 'stale' ? connection.reason : connection.state === 'refused' ? `The server answered ${connection.status}.` : null}
            retryAt={connection.state === 'stale' ? connection.retryAt : null}
            onRetry={live.refresh}
        />
    );
}

function UnreadableStore({ runId, problem, runsHref }: { runId: string; problem: ReadError; runsHref: string }) {
    return (
        <div className="mx-auto w-full max-w-3xl py-10" data-unreadable={problem.kind}>
            <Head title="Workflow store unavailable" />
            <div className="space-y-6">
                <div className="space-y-2">
                    <Text size="sm" className="text-zinc-500 dark:text-zinc-400">
                        Run <code className="font-mono break-all">{runId}</code>
                    </Text>
                    <Heading size="xl" level={1}>
                        Spinto couldn't read the workflow store
                    </Heading>
                </div>
                <ReadErrorCallout error={problem} />
                <Text size="sm" className="text-zinc-500 dark:text-zinc-400">
                    Spinto only reads the store and changed nothing. The page will show this run once the store can be read.
                </Text>
                <Button href={runsHref} icon={ArrowLeftIcon} variant="outline" size="sm">
                    All runs
                </Button>
            </div>
        </div>
    );
}

function MissingRun({ runId, reason, runsHref }: { runId: string; reason: 'malformed' | 'absent'; runsHref: string }) {
    return (
        <div className="mx-auto w-full max-w-3xl py-10" data-missing={reason}>
            <Head title="Run not found" />
            <div className="space-y-4">
                <Text size="sm" className="text-zinc-500 dark:text-zinc-400">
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
        </div>
    );
}
