import { Badge, Breadcrumbs, Button, Callout, Heading } from '@fluxui-dev/react';
import { ArchiveBoxXMarkIcon, BeakerIcon, ExclamationTriangleIcon } from '@fluxui-dev/react/icons';
import type { ReactNode } from 'react';
import type { RunDetail } from '../../contracts/spinto';
import type { Connection } from '../../hooks/useLiveRun';
import { ConnectionStatus } from './ConnectionStatus';
import { Identifier } from './Identifier';
import { KnownValue } from './KnownValue';
import { ReadOnlyActions } from './ReadOnlyActions';
import { StatusBadge } from './StatusBadge';
import { Time } from './Time';
import { formatDuration } from './format';
import { activityLabel, scheduledPhrase, statusLabel, toneFor, toneForActivity, toneText, upcomingWake } from './status';

export interface RunHeaderProps {
    detail: RunDetail;
    runsHref: string;
    connection: Connection;
    paused: boolean;
    now: number;
    onRefresh: () => void;
    onInspect: (id: string) => void;
}

/** The run at a glance: workflow, ID, status, when, how long, its attributes, and the read-only actions. */
export function RunHeader({ detail, runsHref, connection, paused, now, onRefresh, onInspect }: RunHeaderProps) {
    const { run } = detail;
    const tone = toneFor(run.status, run.activity);
    const attributes = Object.entries(run.attributes);
    const failing = run.currentEntry.state === 'value' && run.status === 'failed' ? run.currentEntry.value : null;
    const fixture = run.provenance.source === 'fixture';
    const wake = upcomingWake(run);

    return (
        <header className="space-y-5">
            <Breadcrumbs>
                <Breadcrumbs.Item href={runsHref}>Runs</Breadcrumbs.Item>
                <Breadcrumbs.Item>{run.workflow}</Breadcrumbs.Item>
            </Breadcrumbs>

            <div className="flex flex-wrap items-start justify-between gap-4">
                <div className="min-w-0 space-y-1.5">
                    <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                        <Heading size="xl" level={1} className="break-all">
                            {run.workflow}
                        </Heading>
                        <StatusBadge tone={tone} label={statusLabel(run.status, run.statusRaw)} size="base" />
                        {run.activity !== 'finished' && <span className={`text-sm ${toneText[toneForActivity(run.activity)]}`}>{activityLabel(run.activity)}</span>}
                    </div>
                    <Identifier value={run.id} label="Copy run ID" />
                </div>
                <ReadOnlyActions runId={run.id} status={run.status} />
            </div>

            <dl className="grid grid-cols-2 gap-x-6 gap-y-3 text-sm sm:flex sm:flex-wrap sm:gap-x-10">
                <Meta label="Started">
                    <Time at={run.createdAt} format="date" field="workflow_runs.created_at" />
                </Meta>
                <Meta label="Finished">
                    <KnownValue known={run.finishedAt} labels={{ notYet: 'not yet' }} inlineReason>
                        {(at) => <Time at={at} format="date" field="workflow_runs.finished_at" />}
                    </KnownValue>
                </Meta>
                <Meta label="Duration">
                    <span className="font-mono">{formatDuration(run.durationMs)}</span>
                    {!run.durationIsFinal && <span className="text-zinc-500 dark:text-zinc-400"> so far</span>}
                </Meta>
                <Meta label="Queue">
                    <span className="font-mono">{run.queue}</span>
                </Meta>
                {wake && (
                    <Meta label="Next wake">
                        {!scheduledPhrase(wake, now).startsWith('was due') && <span className="text-zinc-500 italic dark:text-zinc-400">scheduled </span>}
                        <span title={`${wake} UTC (workflow_runs.wake_at)`}>{scheduledPhrase(wake, now)}</span>
                    </Meta>
                )}
                {run.waitingFor.length > 0 && (
                    <Meta label="Waiting for">
                        <span className="font-mono text-xs break-all">{run.waitingFor.join(', ')}</span>
                    </Meta>
                )}
            </dl>

            <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3">
                {attributes.length > 0 ? (
                    <ul className="flex flex-wrap gap-1.5" aria-label="Attributes">
                        {attributes.map(([name, value]) => (
                            <li key={name}>
                                <Badge size="sm" color="zinc">
                                    <span className="text-zinc-500 dark:text-zinc-400">{name}</span>
                                    <span className="ms-1 font-mono">{value}</span>
                                </Badge>
                            </li>
                        ))}
                    </ul>
                ) : (
                    <span className="text-xs text-zinc-500 dark:text-zinc-400">No attributes</span>
                )}
                <ConnectionStatus connection={connection} paused={paused} readAt={run.provenance.readAt} now={now} onRefresh={onRefresh} />
            </div>

            {fixture && (
                <Callout variant="danger" icon={BeakerIcon} heading="Fixture data, not a workflow store" data-fixture-banner>
                    <Callout.Text>Every record on this page comes from a hand-written fixture. It shows how the page looks and proves nothing about the runtime.</Callout.Text>
                </Callout>
            )}

            {run.failure.state === 'value' && (
                <Callout
                    variant="danger"
                    icon={ExclamationTriangleIcon}
                    heading={run.failure.value.firstLine}
                    actions={
                        failing ? (
                            <Button size="sm" variant="ghost" onClick={() => onInspect(failing.id)}>
                                Inspect {failing.name}
                            </Button>
                        ) : undefined
                    }
                />
            )}

            {run.purged && (
                <Callout variant="secondary" icon={ArchiveBoxXMarkIcon} heading="Payloads purged">
                    <Callout.Text>This run was marked to purge its data when it ended, so its input, output, errors and step outputs are gone from the store.</Callout.Text>
                </Callout>
            )}
        </header>
    );
}

function Meta({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div className="min-w-0">
            <dt className="text-xs text-zinc-500 dark:text-zinc-400">{label}</dt>
            <dd className="mt-0.5 text-zinc-900 dark:text-zinc-100">{children}</dd>
        </div>
    );
}
