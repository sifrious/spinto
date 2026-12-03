import { Separator } from '../../../kit';
import type { RunDetail } from '../../../contracts/spinto';
import { KnownValue, Time, describeStatus, labelFor, scheduledPhrase, withCode } from '../../ui';
import { entryState, upcomingWake } from '../status';
import { BehaviorResults } from '../../verification/BehaviorResults';
import { splitChecks } from '../../verification/behaviors';
import { ErrorInspector } from './ErrorInspector';
import { EvidencePanel } from './EvidencePanel';
import { PayloadInspector } from './PayloadInspector';
import { Fact, Facts, Section } from './Section';
import { WaitIndicator } from './WaitIndicator';

/** The run as a whole: what it started with, what it returned or why it failed, and where it came from. */
export function RunInspector({ detail, now }: { detail: RunDetail; now: number }) {
    const { run } = detail;
    const purgedReason = run.purged ? 'Purged when the run ended.' : undefined;
    const { behaviors } = splitChecks(detail.evidence);

    return (
        <div className="space-y-6">
            <PayloadInspector title="Input" payload={detail.input} labels={{ unavailable: purgedReason }} />
            <Separator variant="subtle" />
            <PayloadInspector
                title="Output"
                payload={detail.output}
                labels={{ notYet: "Not yet: the run hasn't finished.", none: run.status === 'failed' ? 'None: the run failed.' : 'No value recorded.' }}
            />
            {detail.error.state !== 'none' && detail.error.state !== 'notYet' && (
                <>
                    <Separator variant="subtle" />
                    <ErrorInspector title="Run error" error={detail.error} />
                </>
            )}
            {behaviors.length > 0 && (
                <>
                    <Separator variant="subtle" />
                    <BehaviorResults checks={behaviors} />
                </>
            )}
            <Separator variant="subtle" />
            <Section title="Context">
                <KnownValue value={detail.contextKeys} reason="below">
                    {(keys) =>
                        keys.length === 0 ? (
                            <p className="text-sm text-zinc-500 dark:text-zinc-400">The run started with no logged context.</p>
                        ) : (
                            <ul className="flex flex-wrap gap-1.5">
                                {keys.map((key) => (
                                    <li key={key} className="rounded bg-zinc-100 px-1.5 py-0.5 font-mono text-xs text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300">
                                        {key}
                                    </li>
                                ))}
                            </ul>
                        )
                    }
                </KnownValue>
                <p className="text-xs text-zinc-500 dark:text-zinc-400">Names only. Context values are never shown, and hidden context isn't named.</p>
            </Section>
            {detail.waits.map((wait) => (
                <div key={wait.token} className="space-y-6">
                    <Separator variant="subtle" />
                    <WaitIndicator
                        now={now}
                        title="Owned token"
                        wait={{
                            token: wait.token,
                            state: wait.state,
                            since: wait.since,
                            timeoutAt: wait.timeoutAt,
                            resumedAt: wait.resumedAt,
                            from: 'wait',
                            source: wait.provenance.source,
                            table: wait.provenance.table,
                        }}
                    />
                </div>
            ))}
            <Separator variant="subtle" />
            <EvidencePanel
                facts={detail.facts}
                checks={detail.evidence}
                rows={[
                    { record: 'Run', provenance: run.provenance },
                    ...detail.waits.map((wait) => ({ record: `Wait ${wait.token}`, provenance: wait.provenance })),
                ]}
            />
        </div>
    );
}

/** The earlier entries of a journal longer than Spinto reads: how many there are, and what that leaves unknown. */
export function UnreadInspector({ detail }: { detail: RunDetail }) {
    const cursor = detail.facts.evidence.bounds.find((bound) => bound.id === 'journal')?.nextCursor;

    return (
        <Section title="Not read">
            <div className="space-y-2 text-sm text-zinc-600 dark:text-zinc-300">
                {detail.facts.evidence.gaps
                    .filter((gap) => gap.kind === 'readLimit')
                    .map((gap) => (
                        <p key={gap.detail}>{withCode(gap.detail)}</p>
                    ))}
                <p>What these entries did isn’t drawn here. They do count towards where the run stands, unless the journal is too long for that too.</p>
                {cursor && (
                    <p>
                        {withCode('An agent can page through them with `inspect_workflow_run` and `journal_cursor`')} <span className="font-mono text-xs break-all">{cursor}</span>.
                    </p>
                )}
            </div>
        </Section>
    );
}

/**
 * Where an unfinished run stands. The runtime writes an entry when a try ends, so whatever is
 * running now has no record yet, and the workflow's code isn't visible to the store.
 */
export function FrontierInspector({ detail, now }: { detail: RunDetail; now: number }) {
    const { run } = detail;
    const reached = run.currentEntry.state === 'value' ? run.currentEntry.value : null;
    const current = detail.entries.find((entry) => entry.id === reached?.id);
    const status = current ? { status: entryState(current), raw: current.statusRaw } : { status: reached?.status ?? '' };
    const wake = upcomingWake(run);

    return (
        <div className="space-y-6">
            <Section title="Where the run stands">
                <Facts>
                    <Fact label="Activity">{labelFor(run.activity)}</Fact>
                    <Fact label="Last entry">{reached ? `${reached.name} (${describeStatus(status).label.toLowerCase()})` : <span className="text-zinc-500">{run.currentEntry.state === 'unknown' ? 'unknown: it is among the entries Spinto didn’t read' : 'none yet'}</span>}</Fact>
                    <Fact label="Next wake">
                        {wake ? (
                            <>
                                <span className="me-1 text-zinc-500 italic dark:text-zinc-400">scheduled</span>
                                <Time value={wake} format="date" /> <span className="text-zinc-500 dark:text-zinc-400">({scheduledPhrase(wake, now)})</span>
                            </>
                        ) : (
                            <span className="text-zinc-500 dark:text-zinc-400">{run.activity === 'running' ? 'none: a worker is running it' : 'none scheduled'}</span>
                        )}
                    </Fact>
                    {run.waitingFor.length > 0 && <Fact label="Waiting for">{run.waitingFor.join(', ')}</Fact>}
                </Facts>
            </Section>
            <Separator variant="subtle" />
            <Section title="What comes next">
                <div className="space-y-2 text-sm text-zinc-600 dark:text-zinc-300">
                    <p>The next step is unknown. The workflow's code decides it, and the store holds only what already happened.</p>
                    <p>
                        A step that is running right now has no record yet: the runtime writes a step's row when a try ends. Spinto shows it as soon as that row
                        exists, and never draws steps it hasn't seen.
                    </p>
                </div>
            </Section>
        </div>
    );
}
