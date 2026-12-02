import { ResourceList, type ListPageProps } from '../../components/admin';
import { ExportControl } from '../../components/export/ExportControl';
import { pageFilters } from '../../components/export/sections';
import { knownValue, Mono, ScheduledTime } from '../../components/ui';
import { formatTries } from '../../components/workflows/status';
import type { ReactNode } from 'react';
import type { RunSummary } from '../../contracts/spinto';

/** Runs that are suspended, and what each one is waiting for. */
export default function WaitingIndex(props: ListPageProps) {
    return (
        <ResourceList
            props={props}
            title="Waiting"
            description="Unfinished runs no worker is running right now: queued, sleeping, waiting for a resume, or waiting to try a failed step again. A time the runtime has planned is marked scheduled, or overdue once it passes without the store recording it."
            noun="waiting runs"
            caption="Waiting runs, newest first"
            actions={<ExportControl kind="waiting" noun="waiting runs" filters={pageFilters(props.table.filters, props.filters)} />}
            searchPlaceholder="Run ID prefix or attribute value"
            cells={{ waitingFor: (run) => <WaitingFor run={run} /> }}
        />
    );
}

/** What a suspended run waits for, from its activity, its pending entry, its tokens and its wake time. */
export function WaitingFor({ run }: { run: RunSummary }) {
    const entry = knownValue(run.currentEntry);
    const wake = knownValue(run.wakeAt);
    const tries = knownValue(run.tries);

    switch (run.activity) {
        case 'awaitingResume': {
            const tokens = run.waitingFor.length > 0 ? run.waitingFor : entry ? [entry.name] : [];

            return (
                <Reason
                    what={
                        <>
                            A resume of{' '}
                            {tokens.length > 0 ? (
                                tokens.map((token, index) => (
                                    <span key={token}>
                                        {index > 0 && ', '}
                                        <Mono className="text-zinc-900 dark:text-white">{token}</Mono>
                                    </span>
                                ))
                            ) : (
                                'a token the store doesn’t name'
                            )}
                        </>
                    }
                    when={wake ? <>not resumed yet · <ScheduledTime value={wake} future="times out" past="timeout was due" /></> : 'not resumed yet · no timeout'}
                />
            );
        }

        case 'sleeping':
            return (
                <Reason
                    what={<>Sleeping{entry && <> in <Mono className="text-zinc-900 dark:text-white">{entry.name}</Mono></>}</>}
                    when={wake ? <ScheduledTime value={wake} future="wakes" past="wake was due" /> : 'the store has no wake time'}
                />
            );

        case 'retryScheduled':
            return (
                <Reason
                    what={
                        <>
                            Another try of{entry ? <> <Mono className="text-zinc-900 dark:text-white">{entry.name}</Mono></> : ' a failed step'}
                            {tries !== null && <span className="text-zinc-500 dark:text-zinc-400"> after {formatTries(tries)}</span>}
                        </>
                    }
                    when={wake ? <ScheduledTime value={wake} future="next try" past="next try was due" /> : 'the store has no retry time'}
                />
            );

        case 'queued':
            return <Reason what="Its next advance, on the queue" when={wake ? <ScheduledTime value={wake} future="due" past="was due" /> : 'due now'} />;

        case 'running':
            return <Reason what="Nothing: a worker holds it" when={null} />;

        case 'overdue':
            return (
                <Reason
                    what={<>A worker to wake it{entry && <> at <Mono className="text-zinc-900 dark:text-white">{entry.name}</Mono></>}</>}
                    when={wake ? <ScheduledTime value={wake} future="wakes" past="wake was due" /> : 'its wake time passed'}
                />
            );

        case 'awaitingWorker':
            return (
                <Reason
                    what={<>A worker to read the resumed{entry ? <> <Mono className="text-zinc-900 dark:text-white">{entry.name}</Mono></> : ' value'}</>}
                    when="resumed, not read yet"
                />
            );

        default:
            return <Reason what="Something the pending entry doesn’t say" when={wake ? <ScheduledTime value={wake} future="wakes" past="wake was due" /> : null} />;
    }
}

function Reason({ what, when }: { what: ReactNode; when: ReactNode }) {
    return (
        <span className="flex max-w-[26rem] min-w-56 flex-col whitespace-normal">
            <span className="text-zinc-700 dark:text-zinc-200">{what}</span>
            {when && <span className="text-xs text-zinc-500 dark:text-zinc-400">{when}</span>}
        </span>
    );
}
