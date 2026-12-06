import { Breadcrumbs, Heading } from '../../kit';
import { Link } from '@inertiajs/react';
import { BoundsNotice, ErrorLine } from '../admin';
import { TraceLinkView } from '../traces/TraceLink';
import type { JobAttempt, JobHistory, RunJobLink } from '../traces/types';
import { Duration, Identifier, KnownValue, Meta, Mono, StatusBadge, StatusWord, Time } from '../ui';
import { ErrorInspector } from '../workflows/inspector/ErrorInspector';
import { EvidencePanel } from '../workflows/inspector/EvidencePanel';
import { Section, SectionLevel } from '../workflows/inspector/Section';

const subtle = 'text-zinc-500 dark:text-zinc-400';
const number = new Intl.NumberFormat('en');

/** One attempt: its outcome, when it finished, how long it took, its trace, and its error. */
function Attempt({ attempt }: { attempt: JobAttempt }) {
    return (
        <li className="space-y-1.5 py-3" data-attempt={attempt.attempt}>
            <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                <span className="text-sm font-medium text-zinc-900 dark:text-white">Attempt {attempt.attempt}</span>
                <KnownValue value={attempt.outcome} labels={{ unknown: 'outcome not observed' }}>
                    {(outcome) => <StatusBadge status={outcome} />}
                </KnownValue>
                {attempt.source === 'derived' && <span className={`text-xs ${subtle}`}>not observed</span>}
            </div>
            <dl className="flex flex-wrap gap-x-8 gap-y-2 text-sm">
                <Meta label="Finished">
                    <KnownValue value={attempt.finishedAt}>{(at) => <Time value={at} format="date" />}</KnownValue>
                </Meta>
                <Meta label="Duration">
                    <KnownValue value={attempt.durationMs}>{(ms) => <Duration ms={ms} />}</KnownValue>
                </Meta>
                <Meta label="Trace">
                    <TraceLinkView trace={attempt.trace} />
                </Meta>
            </dl>
            {attempt.error.state !== 'none' && (
                <div className="text-sm">
                    <KnownValue value={attempt.error} labels={{ unknown: 'error not observed', unsupported: 'error not kept' }} reason="below">
                        {(error) => <ErrorLine error={error} />}
                    </KnownValue>
                </div>
            )}
        </li>
    );
}

/** A run the job advanced: the workflow, which attempt advanced it, and how the advance ended (SPEC R25). */
function AdvancedRun({ link, base }: { link: RunJobLink; base: string }) {
    return (
        <li className="flex flex-wrap items-center gap-x-3 gap-y-1 py-2.5 text-sm" data-run={link.runId}>
            <Link href={`${base}/runs/${encodeURIComponent(link.runId)}`} className="font-medium text-zinc-900 underline-offset-4 hover:underline dark:text-white">
                <Mono>{link.workflow}</Mono>
                <span className={`font-mono text-xs ${subtle}`}> {link.runId.slice(0, 8)}…</span>
            </Link>
            <span className={subtle}>attempt {link.jobAttempt}</span>
            <KnownValue value={link.advanceOutcome} labels={{ unknown: 'advance outcome not observed' }}>
                {(outcome) => <StatusWord status={outcome} />}
            </KnownValue>
            <KnownValue value={link.advancedAt}>{(at) => <Time value={at} className={`text-xs ${subtle}`} />}</KnownValue>
        </li>
    );
}

/**
 * One job as Spinto's observer saw it: every attempt with its outcome, duration, error and trace, the error it failed
 * for good with, and the workflow runs it advanced (SPEC R23, R25, R30). Nothing here is the runtime's: a queue keeps no
 * history of a job once it finishes, so attempts before Spinto was installed, or past its retention, aren't listed.
 */
export function JobHistoryView({ history, base }: { history: JobHistory; base: string }) {
    const last = history.attempts.at(-1);
    const repeats = new Set(history.attempts.map((attempt) => attempt.attempt)).size < history.attempts.length;

    return (
        <div className="space-y-8" data-job={history.job}>
            <header className="space-y-4">
                <Breadcrumbs>
                    <Breadcrumbs.Item href={`${base}/traces`}>Traces</Breadcrumbs.Item>
                    <Breadcrumbs.Item>
                        <KnownValue value={history.name} labels={{ unknown: 'Unnamed job', unsupported: 'Unnamed job' }} />
                    </Breadcrumbs.Item>
                </Breadcrumbs>
                <div className="min-w-0 space-y-1.5">
                    <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                        <Heading size="xl" level={1} className="break-all">
                            <KnownValue value={history.name} labels={{ unknown: 'Unnamed job', unsupported: 'Unnamed job' }} />
                        </Heading>
                        {last?.outcome.state === 'value' && <StatusBadge status={last.outcome.value} size="base" />}
                    </div>
                    <Identifier value={history.job} label="job" full />
                </div>
                <dl className="grid grid-cols-2 gap-x-6 gap-y-3 text-sm sm:flex sm:flex-wrap sm:gap-x-10">
                    <Meta label="Queue">
                        <KnownValue value={history.queue}>{(queue) => <Mono>{queue}</Mono>}</KnownValue>
                    </Meta>
                    <Meta label="Attempts">
                        <span className="tabular-nums">{number.format(history.attempts.length)}</span>
                    </Meta>
                    <Meta label="Runs advanced">
                        <span className="tabular-nums">{number.format(new Set(history.runs.map((link) => link.runId)).size)}</span>
                    </Meta>
                </dl>
            </header>

            <BoundsNotice bounds={history.bounds} />

            <SectionLevel level={2}>
                <div className="grid gap-10 lg:grid-cols-[minmax(0,1fr)_22rem] xl:grid-cols-[minmax(0,1fr)_26rem]">
                    <div className="min-w-0 space-y-8">
                        <ErrorInspector title="Failed for good with" error={history.failed} />
                        <Section title="Attempts">
                            {repeats && (
                                <p className={`text-sm ${subtle}`}>
                                    The numbers repeat because the job was put back on its queue after it failed, as <Mono>queue:retry</Mono> does. The attempts
                                    are in the order they ended.
                                </p>
                            )}
                            <ol aria-label="Attempts, first to last" className="divide-y divide-zinc-100 dark:divide-white/5">
                                {/* A retried job counts from 1 again, so a number alone isn't a key. */}
                                {history.attempts.map((attempt, index) => (
                                    <Attempt key={index} attempt={attempt} />
                                ))}
                            </ol>
                        </Section>
                    </div>
                    <aside className="min-w-0 space-y-8" aria-label="Runs and evidence">
                        <Section title="Runs it advanced">
                            {history.runs.length > 0 ? (
                                <ul aria-label="Runs the job advanced" className="divide-y divide-zinc-100 dark:divide-white/5">
                                    {history.runs.map((link) => (
                                        <AdvancedRun key={`${link.runId}:${link.jobAttempt}`} link={link} base={base} />
                                    ))}
                                </ul>
                            ) : (
                                <p className={`text-sm ${subtle}`}>No attempt of this job advanced a workflow run.</p>
                            )}
                        </Section>
                        <EvidencePanel checks={[]} rows={[{ record: 'Job history', provenance: history.provenance }]} />
                    </aside>
                </div>
            </SectionLevel>
        </div>
    );
}
