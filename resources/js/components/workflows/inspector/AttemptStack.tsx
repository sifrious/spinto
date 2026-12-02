import { Callout } from '@fluxui-dev/react';
import { EyeIcon, InformationCircleIcon } from '@fluxui-dev/react/icons';
import type { Attempt, Entry, Source } from '../../../contracts/spinto';
import { KnownValue, StatusWord, Time, scheduledPhrase } from '../../ui';
import { formatTries } from '../status';
import { Section } from './Section';

/** Where Spinto learned of a try, in words. */
const sources: Partial<Record<Source, string>> = {
    workflowStore: 'from workflow_steps',
    observation: 'observed by Spinto',
    derived: 'from the try count',
    fixture: 'fixture',
};

/**
 * A step's tries, oldest first. The runtime keeps a try count and the last failed try's error, so
 * earlier tries say plainly what wasn't recorded and why. A try Spinto's observer saw says so, and
 * so does a try a stopped worker cut short, which the runtime never counts.
 */
export function AttemptStack({ entry, now }: { entry: Entry; now: number }) {
    const observed = entry.attempts.some((attempt) => attempt.source === 'observation');
    const interrupted = entry.attempts.filter((attempt) => attempt.outcome === 'interrupted').length;

    return (
        <Section title={formatTries(entry.tries)} id={`tries-${entry.index}`} aside={interrupted > 0 ? <InterruptedCount count={interrupted} /> : undefined}>
            {entry.attempts.length > 0 ? (
                <ol className="space-y-3" data-attempts>
                    {entry.attempts.map((attempt, index) => (
                        <AttemptRow key={`${attempt.number}:${index}`} attempt={attempt} now={now} />
                    ))}
                </ol>
            ) : (
                <p className="text-sm text-zinc-500 dark:text-zinc-400">No try has ended yet, so the runtime has nothing to record.</p>
            )}
            <Callout variant="secondary" icon={InformationCircleIcon}>
                <Callout.Text>
                    {observed
                        ? "The runtime counts a try when it ends. Tries marked observed by Spinto come from Spinto's own observer, which also sees a try a stopped worker cut short. Before Spinto was installed, or while it wasn't watching, such a try can still be missing."
                        : "The runtime counts a try when it ends. A try interrupted by a crashed or stopped worker isn't counted, so the step may have run more often than this shows."}
                </Callout.Text>
            </Callout>
        </Section>
    );
}

/** "1 interrupted": tries the runtime's count leaves out. */
function InterruptedCount({ count }: { count: number }) {
    return <StatusWord status="interrupted" label={`${count} interrupted`} className="text-xs" />;
}

function AttemptRow({ attempt, now }: { attempt: Attempt; now: number }) {
    const interrupted = attempt.outcome === 'interrupted';

    return (
        <li className="grid grid-cols-[3.5rem_minmax(0,1fr)] gap-x-3 text-sm" data-attempt={attempt.number} data-outcome={attempt.outcome} data-source={attempt.source}>
            <span className="font-medium text-zinc-900 tabular-nums dark:text-white">Try {attempt.number}</span>
            <div className="min-w-0 space-y-1">
                <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                    {/* A try that failed before a later one is just `failed` to the runtime; on its own it reads as the step's end. */}
                    <StatusWord status={attempt.outcome} label={attempt.outcome === 'failed' ? 'Failed, then tried again' : undefined} />
                    <AttemptSource source={attempt.source} />
                </div>
                {interrupted && (
                    <p className="text-xs text-zinc-600 dark:text-zinc-300">
                        Spinto saw this try start, and its worker’s job ended before the try did. The runtime doesn’t count such a try, so its own count leaves it out.
                    </p>
                )}
                <dl className="grid grid-cols-[4.5rem_minmax(0,1fr)] gap-x-2 gap-y-1 text-xs">
                    <dt className="text-zinc-500 dark:text-zinc-400">{interrupted ? 'Cut short' : 'Ended'}</dt>
                    <dd>
                        <KnownValue value={attempt.finishedAt} reason="below">{(at) => <Time value={at} format="clock" />}</KnownValue>
                    </dd>
                    {attempt.error.state !== 'none' && (
                        <>
                            <dt className="text-zinc-500 dark:text-zinc-400">Error</dt>
                            <dd className="break-words">
                                <KnownValue value={attempt.error} reason="below">{(error) => <span className="font-mono text-red-700 dark:text-red-400">{error.firstLine}</span>}</KnownValue>
                            </dd>
                        </>
                    )}
                    {attempt.retryAt.state === 'value' && (
                        <>
                            <dt className="text-zinc-500 dark:text-zinc-400">Next try</dt>
                            <dd>
                                <span className="me-1 text-zinc-500 italic dark:text-zinc-400">scheduled</span>
                                <Time value={attempt.retryAt.value} format="clock" /> <span className="text-zinc-500 dark:text-zinc-400">({scheduledPhrase(attempt.retryAt.value, now)})</span>
                            </dd>
                        </>
                    )}
                </dl>
            </div>
        </li>
    );
}

/** Where the try came from. An observed try carries an eye, so it reads apart from what the store recorded. */
function AttemptSource({ source }: { source: Source }) {
    const label = sources[source] ?? source;

    if (source === 'observation') {
        return (
            <span className="inline-flex items-center gap-1 rounded-full bg-indigo-50 px-1.5 py-0.5 text-[0.6875rem] font-medium text-indigo-700 dark:bg-indigo-400/15 dark:text-indigo-300" data-observed="">
                <EyeIcon variant="micro" className="size-3" aria-hidden="true" />
                {label}
            </span>
        );
    }

    return <span className="text-[0.6875rem] text-zinc-500 dark:text-zinc-400">{label}</span>;
}
