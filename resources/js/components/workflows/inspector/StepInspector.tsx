import { Separator } from '../../../kit';
import type { Entry, RunDetail } from '../../../contracts/spinto';
import { Duration, KnownValue, Time, between, formatOffset, scheduledPhrase } from '../../ui';
import { formatTries } from '../status';
import { BehaviorResults } from '../../verification/BehaviorResults';
import { splitChecks } from '../../verification/behaviors';
import { AttemptStack } from './AttemptStack';
import { ErrorInspector } from './ErrorInspector';
import { EvidencePanel } from './EvidencePanel';
import { PayloadInspector } from './PayloadInspector';
import { Fact, Facts, Section } from './Section';
import { WaitIndicator } from './WaitIndicator';
import { waitFor } from './waits';

const wakeLabels = { step: 'Next try', sleep: 'Wakes', wait: 'Times out', inbox: 'Times out', unrecognized: 'Wakes' } as const;

/** One journal entry: when it ran, its tries or its wait, its output and its error. */
export function StepInspector({ detail, entry, now }: { detail: RunDetail; entry: Entry; now: number }) {
    const origin = detail.run.createdAt;
    const isStep = entry.kind === 'step';
    const isWait = entry.kind === 'wait' || entry.kind === 'inbox';
    const pending = entry.status === 'pending';
    const { behaviors } = splitChecks(detail.evidence);

    return (
        <div className="space-y-6">
            <Section title="Timing">
                <Facts>
                    <Fact label="Started" note={isStep ? 'When the first recorded try began.' : undefined}>
                        <Time value={entry.startedAt} format="clock" field="workflow_steps.started_at" />{' '}
                        <span className="font-mono text-xs text-zinc-500 dark:text-zinc-400">{formatOffset(between(origin, entry.startedAt))}</span>
                    </Fact>
                    <Fact label="Finished">
                        <KnownValue value={entry.finishedAt} reason="below">
                            {(at) => (
                                <>
                                    <Time value={at} format="clock" field="workflow_steps.finished_at" />{' '}
                                    <span className="font-mono text-xs text-zinc-500 dark:text-zinc-400">{formatOffset(between(origin, at))}</span>
                                </>
                            )}
                        </KnownValue>
                    </Fact>
                    {entry.wakeAt.state === 'value' && (
                        <Fact label={wakeLabels[entry.kind]} note={pending ? undefined : 'Scheduled when the entry began; the actual finish is above.'}>
                            <span className="me-1 text-zinc-500 italic dark:text-zinc-400">scheduled</span>
                            <Time value={entry.wakeAt.value} format={isWait ? 'date' : 'clock'} field="workflow_steps.wake_at" />{' '}
                            {pending && <span className="text-zinc-500 dark:text-zinc-400">({scheduledPhrase(entry.wakeAt.value, now)})</span>}
                        </Fact>
                    )}
                    <Fact
                        label="Duration"
                        note={
                            isStep
                                ? entry.tries > 1
                                    ? `Spans all ${entry.tries} tries, including the backoff waits between them.`
                                    : 'From the start of the try to its end.'
                                : undefined
                        }
                    >
                        {pending && entry.durationMs.state === 'notYet' ? (
                            <Duration ms={between(entry.startedAt, detail.run.provenance.readAt)} final={false} />
                        ) : (
                            <KnownValue value={entry.durationMs} reason="below">
                                {(ms) => <Duration ms={ms} />}
                            </KnownValue>
                        )}
                    </Fact>
                    {isStep && <Fact label="Tries">{formatTries(entry.tries)}</Fact>}
                    <Fact label="Journal">
                        #{entry.index + 1} of {(detail.entries.at(-1)?.index ?? entry.index) + 1}, in the order the run first reached them
                    </Fact>
                </Facts>
            </Section>

            {isStep && (
                <>
                    <Separator variant="subtle" />
                    <AttemptStack entry={entry} now={now} />
                </>
            )}

            {isWait && (
                <>
                    <Separator variant="subtle" />
                    <WaitIndicator wait={waitFor(entry, detail.waits)} now={now} title={entry.kind === 'inbox' ? 'Inbox read' : 'Wait'} />
                </>
            )}

            {entry.error.state !== 'none' && entry.error.state !== 'notYet' && (
                <>
                    <Separator variant="subtle" />
                    <ErrorInspector
                        title={pending ? 'Last error' : 'Error'}
                        error={entry.error}
                        note={entry.tries > 1 || pending ? "The runtime keeps the last failed try's error only." : undefined}
                    />
                </>
            )}

            <Separator variant="subtle" />
            <PayloadInspector
                title={isWait ? 'Delivered value' : 'Output'}
                payload={entry.output}
                labels={{
                    none: entry.kind === 'sleep' ? 'A sleep has no output.' : 'No value recorded.',
                    notYet: pending ? (isWait ? 'Nothing delivered yet.' : 'No try has succeeded yet.') : 'Not yet.',
                }}
            />

            {behaviors.length > 0 && (
                <>
                    <Separator variant="subtle" />
                    <BehaviorResults checks={behaviors} />
                </>
            )}

            <Separator variant="subtle" />
            <EvidencePanel
                checks={detail.evidence}
                rows={[
                    { record: 'Entry', provenance: entry.provenance },
                    { record: 'Run', provenance: detail.run.provenance },
                ]}
            />
        </div>
    );
}
