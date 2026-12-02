import { Callout } from '@fluxui-dev/react';
import { InformationCircleIcon } from '@fluxui-dev/react/icons';
import type { Attempt, AttemptOutcome, Entry, Tone } from '../../../contracts/spinto';
import { KnownValue } from '../KnownValue';
import { StatusWord } from '../StatusBadge';
import { Time } from '../Time';
import { formatRelative, formatTries } from '../format';
import { toneText } from '../status';
import { Section } from './Section';

const outcomes: Record<AttemptOutcome, { label: string; tone: Tone }> = {
    succeeded: { label: 'succeeded', tone: 'success' },
    failed: { label: 'failed, then tried again', tone: 'danger' },
    failedWillRetry: { label: 'failed, retry scheduled', tone: 'warning' },
    failedFinal: { label: 'failed for good', tone: 'danger' },
    interrupted: { label: 'interrupted: the worker stopped mid-try', tone: 'warning' },
};

/**
 * A step's tries, oldest first. The runtime keeps a try count and the last failed try's error, so
 * earlier tries say plainly what wasn't recorded and why.
 */
export function AttemptStack({ entry, now }: { entry: Entry; now: number }) {
    return (
        <Section title={formatTries(entry.tries)} id={`tries-${entry.index}`}>
            {entry.attempts.length > 0 ? (
                <ol className="space-y-3" data-attempts>
                    {entry.attempts.map((attempt) => (
                        <AttemptRow key={attempt.number} attempt={attempt} now={now} />
                    ))}
                </ol>
            ) : (
                <p className="text-sm text-zinc-500 dark:text-zinc-400">No try has ended yet, so the runtime has nothing to record.</p>
            )}
            <Callout variant="secondary" icon={InformationCircleIcon}>
                <Callout.Text>
                    The runtime counts a try when it ends. A try interrupted by a crashed or stopped worker isn't counted, so the step may have run more often than
                    this shows.
                </Callout.Text>
            </Callout>
        </Section>
    );
}

function AttemptRow({ attempt, now }: { attempt: Attempt; now: number }) {
    const outcome = outcomes[attempt.outcome];

    return (
        <li className="grid grid-cols-[3.5rem_minmax(0,1fr)] gap-x-3 text-sm" data-attempt={attempt.number}>
            <span className="font-medium text-zinc-900 tabular-nums dark:text-white">Try {attempt.number}</span>
            <div className="min-w-0 space-y-1">
                <StatusWord tone={outcome.tone} label={outcome.label} className={toneText[outcome.tone]} />
                <dl className="grid grid-cols-[4.5rem_minmax(0,1fr)] gap-x-2 gap-y-1 text-xs">
                    <dt className="text-zinc-500 dark:text-zinc-400">Ended</dt>
                    <dd>
                        <KnownValue known={attempt.finishedAt}>{(at) => <Time at={at} />}</KnownValue>
                    </dd>
                    {attempt.error.state !== 'none' && (
                        <>
                            <dt className="text-zinc-500 dark:text-zinc-400">Error</dt>
                            <dd className="break-words">
                                <KnownValue known={attempt.error}>{(error) => <span className="font-mono text-red-700 dark:text-red-400">{error.firstLine}</span>}</KnownValue>
                            </dd>
                        </>
                    )}
                    {attempt.retryAt.state === 'value' && (
                        <>
                            <dt className="text-zinc-500 dark:text-zinc-400">Next try</dt>
                            <dd>
                                <span className="me-1 text-zinc-500 italic dark:text-zinc-400">scheduled</span>
                                <Time at={attempt.retryAt.value} /> <span className="text-zinc-500 dark:text-zinc-400">({formatRelative(attempt.retryAt.value, now)})</span>
                            </dd>
                        </>
                    )}
                </dl>
            </div>
        </li>
    );
}
