import { ResourceList, type ListPageProps } from '@/components/admin';
import { knownValue, Mono, ScheduledTime } from '@/components/ui';
import type { ReactNode } from 'react';
import type { RunSummary } from '@/contracts/spinto';

/** Runs that are suspended, and what each one is waiting for. */
export default function WaitingIndex(props: ListPageProps) {
    return (
        <ResourceList
            props={props}
            title="Waiting"
            description="Unfinished runs no worker is running right now: queued, sleeping, waiting for a resume, or waiting to try a failed step again. Times the runtime has planned are marked scheduled until the store records them."
            noun="waiting runs"
            caption="Waiting runs, newest first"
            searchPlaceholder="Run ID prefix or attribute value"
            cells={{ waitingFor: (run) => <WaitingFor run={run} /> }}
        />
    );
}

/** What a suspended run waits for, from its activity, its pending entry, its tokens and its wake time. */
function WaitingFor({ run }: { run: RunSummary }) {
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
                    when={wake ? <>not resumed yet · times out <ScheduledTime value={wake} /></> : 'not resumed yet · no timeout'}
                />
            );
        }

        case 'sleeping':
            return (
                <Reason
                    what={<>Sleeping{entry && <> in <Mono className="text-zinc-900 dark:text-white">{entry.name}</Mono></>}</>}
                    when={wake ? <>wakes <ScheduledTime value={wake} /></> : 'the store has no wake time'}
                />
            );

        case 'retryScheduled':
            return (
                <Reason
                    what={
                        <>
                            Another try of{entry ? <> <Mono className="text-zinc-900 dark:text-white">{entry.name}</Mono></> : ' a failed step'}
                            {tries !== null && <span className="text-zinc-500 dark:text-zinc-400"> after {tries === 1 ? '1 try' : `${tries} tries`}</span>}
                        </>
                    }
                    when={wake ? <>next try <ScheduledTime value={wake} /></> : 'the store has no retry time'}
                />
            );

        case 'queued':
            return <Reason what="Its next advance, on the queue" when={wake ? <ScheduledTime value={wake} /> : 'due now'} />;

        case 'running':
            return <Reason what="Nothing: a worker holds it" when={null} />;

        default:
            return <Reason what="Something the pending entry doesn’t say" when={wake ? <ScheduledTime value={wake} /> : null} />;
    }
}

function Reason({ what, when }: { what: ReactNode; when: ReactNode }) {
    return (
        <span className="flex min-w-0 flex-col">
            <span className="truncate text-zinc-700 dark:text-zinc-200">{what}</span>
            {when && <span className="text-xs text-zinc-500 dark:text-zinc-400">{when}</span>}
        </span>
    );
}
