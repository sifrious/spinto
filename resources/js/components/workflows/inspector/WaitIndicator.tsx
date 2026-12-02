import type { Tone, WaitState } from '../../../contracts/spinto';
import { CopyButton } from '../CopyButton';
import { KnownValue } from '../KnownValue';
import { StatusWord } from '../StatusBadge';
import { Time } from '../Time';
import { between, formatDuration, formatRelative } from '../format';
import { toneText } from '../status';
import { Fact, Facts, Section } from './Section';
import { type ResolvedWait, waitStateWords } from './waits';

const stateTones: Record<WaitState | 'unknown', Tone> = {
    waiting: 'info',
    resumed: 'success',
    timedOut: 'warning',
    claimed: 'neutral',
    unknown: 'neutral',
};

/**
 * A wait's token and what happened to it: since when, its scheduled timeout, and the actual resume.
 * The timeout is a plan; only the resume time is something that happened.
 */
export function WaitIndicator({ wait, now, title = 'Wait' }: { wait: ResolvedWait; now: number; title?: string }) {
    const tone = stateTones[wait.state];
    const comparison =
        wait.since.state === 'value' && wait.resumedAt.state === 'value'
            ? `Resumed ${formatDuration(between(wait.since.value, wait.resumedAt.value))} after it began${
                  wait.timeoutAt.state === 'value' ? `, ${formatDuration(between(wait.resumedAt.value, wait.timeoutAt.value))} before its timeout` : ''
              }.`
            : null;

    return (
        <Section title={title}>
            <Facts>
                <Fact label="Token">
                    <span className="inline-flex max-w-full items-center gap-1">
                        <code className="truncate font-mono text-xs">{wait.token}</code>
                        <CopyButton text={wait.token} label="Copy the token" />
                    </span>
                </Fact>
                <Fact label="State">
                    <StatusWord tone={tone} label={waitStateWords[wait.state]} className={toneText[tone]} />
                </Fact>
                <Fact label="Since">
                    <KnownValue known={wait.since}>
                        {(at) => (
                            <>
                                <Time at={at} format="date" /> <span className="text-zinc-500 dark:text-zinc-400">({formatRelative(at, now)})</span>
                            </>
                        )}
                    </KnownValue>
                </Fact>
                <Fact label="Timeout">
                    <KnownValue known={wait.timeoutAt} labels={{ none: 'no timeout' }}>
                        {(at) => (
                            <>
                                <span className="me-1 text-zinc-500 italic dark:text-zinc-400">scheduled</span>
                                <Time at={at} format="date" />{' '}
                                {wait.state === 'waiting' && <span className="text-zinc-500 dark:text-zinc-400">({formatRelative(at, now)})</span>}
                            </>
                        )}
                    </KnownValue>
                </Fact>
                <Fact label="Resumed" note={comparison}>
                    <KnownValue known={wait.resumedAt} labels={{ notYet: 'not yet', none: wait.state === 'timedOut' ? 'never: it timed out' : 'none' }}>
                        {(at) => <Time at={at} format="date" />}
                    </KnownValue>
                </Fact>
            </Facts>
            <p className="text-xs text-zinc-500 dark:text-zinc-400">{waitSourceNote(wait)}</p>
        </Section>
    );
}

/** Where the wait's record came from, in the reader's own terms. */
export function waitSourceNote(wait: ResolvedWait): string {
    if (wait.from === 'journal') {
        return 'Read from the journal entry. The store keeps a waits row only while the run owns the token.';
    }

    if (wait.table === 'workflow_waits') return 'Read from workflow_waits, which holds a token while the run owns it.';
    if (wait.table) return `Read from ${wait.table}.`;

    return wait.source === 'runtimeApi' ? 'Read through the runtime API.' : 'Read from the workflow store.';
}
