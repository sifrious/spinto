/*
 * A development-only gallery of Spinto's visualization fields, drawn from the serialized runs in tests/fixtures/ and
 * the figures in components/visualization/figures.ts. The production build never includes it.
 *
 *     npx vite --port 5199
 *     open http://localhost:5199/vendor/spinto/resources/js/test/preview/visualizations.html?theme=dark
 */
import { type ReactNode, useState } from 'react';
import { createRoot } from 'react-dom/client';
import checksInterrupted from '../../../../tests/fixtures/checks.interrupted.json';
import completed from '../../../../tests/fixtures/run-detail.completed.json';
import failed from '../../../../tests/fixtures/run-detail.failed.json';
import retrying from '../../../../tests/fixtures/run-detail.retrying.json';
import waiting from '../../../../tests/fixtures/run-detail.waiting.json';
import workerSightings from '../../../../tests/fixtures/observations.workers.json';
import page from '../../../../tests/fixtures/runs.page.json';
import type { Workers } from '../../contracts/observations';
import type { RunDetail, RunSummary } from '../../contracts/spinto';
import { attempts, mcp, reader, recovery, statusIllustration, tries } from '../../components/visualization/figures';
import {
    checkMatrix,
    ClusterField,
    failureClusters,
    LayerField,
    MatrixField,
    NetworkField,
    ReplayView,
    runDiff,
    runNetwork,
    runTimeline,
    statusClusters,
    TimelineField,
    usePlayhead,
    workerTimeline,
    workflowShape,
} from '../../components/visualization';
import { usePrefersReducedMotion } from '../../hooks/useBrowser';
import { failedRun, run } from '../fixtures';

const done = completed as unknown as RunDetail;
const broken = failed as unknown as RunDetail;
const retry = retrying as unknown as RunDetail;
const paused = waiting as unknown as RunDetail;
const summaries = (page as unknown as { items: RunSummary[] }).items;

function Section({ eyebrow, children }: { eyebrow: string; children: ReactNode }) {
    return (
        <section>
            <p className="eyebrow">{eyebrow}</p>
            {children}
        </section>
    );
}

function Selectable({ render }: { render: (selected: string | null, onSelect: (id: string) => void) => ReactNode }) {
    const [selected, setSelected] = useState<string | null>(null);

    return (
        <div>
            {render(selected, (id) => setSelected((current) => (current === id ? null : id)))}
            <p className="selected">selected: {selected ?? 'nothing'}</p>
        </div>
    );
}

function ReaderIllustration({ reducedMotion }: { reducedMotion: boolean }) {
    const playhead = usePlayhead(reader.motion!.length + 1200, { loop: true, reducedMotion });

    return <NetworkField input={reader.input} title={reader.title} description={reader.description} motion={reader.motion} at={playhead.at} reducedMotion={reducedMotion} />;
}

function Gallery() {
    const reducedMotion = usePrefersReducedMotion();
    const shape = workflowShape([done, broken, retry, paused]);
    const diff = runDiff(broken, done);
    const failures = failureClusters([failedRun, { ...failedRun, id: 'f2' }, { ...failedRun, id: 'f3', workflow: 'billing.invoice_month' }, run()]);

    return (
        <main>
            <h1>Visualization fields</h1>
            <p className="lede">Every view in resources/js/components/visualization/registry.ts, drawn from serialized runs of the example application. Illustrations say so.</p>

            <Section eyebrow="01 · run.replay">
                <ReplayView detail={done} reducedMotion={reducedMotion} />
            </Section>
            <Section eyebrow="02 · run.graph, waiting on approval">
                <Selectable render={(selected, onSelect) => <NetworkField input={runNetwork(paused)} title={paused.run.workflow} description="A run waiting on its approval. What comes next isn’t known until it resumes." selected={selected} onSelect={onSelect} />} />
            </Section>
            <Section eyebrow="03 · run.timeline">
                <TimelineField input={runTimeline(done, Date.parse(done.run.lastActivityAt))} title="Recorded times" description="Each entry from when it was reached to when it finished." />
            </Section>
            <Section eyebrow="04 · workflow.shape">
                <NetworkField input={shape} title={`${done.run.workflow}, observed shape`} description={`The paths ${shape.runs} runs took; thicker lines are paths more of them took. Built from those runs, not from a declared definition.`} />
            </Section>
            <Section eyebrow="05 · run.diff">
                <NetworkField input={diff} title="A failed run and a completed run" description="Entries matched by id: in both, changed, or reached by one run only." />
            </Section>
            <Section eyebrow="06 · runs.byStatus and runs.failureGroups">
                <div className="pair">
                    <Selectable render={(selected, onSelect) => <ClusterField input={statusClusters(summaries)} title="Runs by status" description="The newest page of runs, by status now." selected={selected} onSelect={onSelect} />} />
                    <ClusterField input={failures} title="Failures by cause" description="Failed runs by workflow, entry and first error line." />
                </div>
            </Section>
            <Section eyebrow="07 · checks.matrix">
                <MatrixField input={checkMatrix([checksInterrupted as unknown as RunDetail, done, broken])} title="Behaviors across runs" description="A run with no result for a behavior shows as not evaluated." />
            </Section>
            <Section eyebrow="08 · run.attempts">
                <Selectable render={(selected, onSelect) => <NetworkField input={attempts.input} title={attempts.title} description={attempts.description} selected={selected} onSelect={onSelect} />} />
            </Section>
            <Section eyebrow="09 · run.tries">
                <TimelineField input={tries.input} title={tries.title} description={tries.description} />
            </Section>
            <Section eyebrow="10 · workers.timeline">
                <TimelineField input={workerTimeline(workerSightings as unknown as Workers)} title="Workers" description="Each worker from when it started to its last check-in. The killed worker missed its next one." />
            </Section>
            <Section eyebrow="11 · Illustrations">
                <div className="stack">
                    <ReaderIllustration reducedMotion={reducedMotion} />
                    <LayerField input={mcp.input} title={mcp.title} description={mcp.description} />
                    <TimelineField input={recovery.input} title={recovery.title} description={recovery.description} />
                    <ClusterField input={statusIllustration.input} title={statusIllustration.title} description={statusIllustration.description} />
                </div>
            </Section>
        </main>
    );
}

createRoot(document.getElementById('app')!).render(<Gallery />);
