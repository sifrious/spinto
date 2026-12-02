import { Badge } from '@fluxui-dev/react';
import { EyeIcon } from '@fluxui-dev/react/icons';
import { useEffect, useRef, type ReactNode } from 'react';
import type { Known, Table } from '../../contracts/spinto';
import { ResourceTable, TableSection } from '../admin';
import { CloudPointer } from '../platform/Cloud';
import type { CloudLink } from '../platform/types';
import { EmptyState, Mono } from '../ui';
import type { Worker, Workers } from './types';

/** The machine and the process: `web-1 · pid 4182`. */
export function WorkerProcess({ worker }: { worker: Pick<Worker, 'host' | 'pid'> }) {
    return (
        <span className="whitespace-nowrap">
            <Mono className="text-zinc-900 dark:text-white">{worker.host}</Mono>
            <span className="text-xs text-zinc-500 dark:text-zinc-400"> · pid {worker.pid}</span>
        </span>
    );
}

/** The queues a worker takes jobs from, in the order it works them. */
export function WorkerQueues({ queues }: { queues: string[] }) {
    return (
        <ol className="flex flex-wrap items-center gap-1" aria-label="Queues, in the order the worker works them">
            {queues.map((queue, index) => (
                <li key={queue} className="flex items-center gap-1">
                    {index > 0 && (
                        <span aria-hidden="true" className="text-zinc-400 dark:text-zinc-500">
                            ›
                        </span>
                    )}
                    <Mono className="rounded bg-zinc-100 px-1.5 py-0.5 text-xs text-zinc-700 dark:bg-white/10 dark:text-zinc-200">{queue}</Mono>
                </li>
            ))}
        </ol>
    );
}

/** The cells a workers table draws itself, by column key. */
export const workerCells: Partial<Record<string, (row: Worker) => ReactNode>> = {
    host: (row) => <WorkerProcess worker={row} />,
    queues: (row) => <WorkerQueues queues={row.queues} />,
    connection: (row) => <Mono>{row.connection}</Mono>,
};

/** `30 seconds`, `2 minutes`, `90 seconds`. */
export function inWords(seconds: number): string {
    if (seconds >= 60 && seconds % 60 === 0) return seconds === 60 ? '1 minute' : `${seconds / 60} minutes`;

    return seconds === 1 ? '1 second' : `${seconds} seconds`;
}

/** "Observed by Spinto": the list is Spinto's own record of check-ins, not the runtime's. */
export function ObservedBySpinto() {
    return (
        <Badge size="sm" color="indigo" icon={EyeIcon} iconVariant="micro">
            observed by Spinto
        </Badge>
    );
}

/**
 * The queue worker processes that checked in with Spinto, each seen or not seen, with its last check-in, its
 * connection and its queues (SPEC R26). The runtime keeps no list of workers, so this one is Spinto's own observation,
 * and says so. On Laravel Cloud, Cloud's own worker charts are a link away.
 */
export function WorkersTable({ table, workers, cloud }: { table: Table; workers: Workers; cloud: Known<CloudLink> }) {
    const interval = inWords(workers.checkInSeconds);
    const missedAfter = inWords(workers.checkInSeconds * 2);
    const listed = workers.workers.length > 0;
    const tableArea = useRef<HTMLDivElement>(null);

    // A worker row links nowhere, so a table wider than the page has nothing for a keyboard to focus and scroll by.
    // Flux's Table takes no props for the div it scrolls in, so this names that div and puts it in the tab order.
    useEffect(() => {
        const scrollArea = tableArea.current?.querySelector('[data-flux-table]')?.parentElement;
        scrollArea?.setAttribute('tabindex', '0');
        scrollArea?.setAttribute('role', 'region');
        scrollArea?.setAttribute('aria-label', 'Workers table, scrollable');
    }, [listed]);

    return (
        <div className="space-y-4">
            <div className="flex flex-wrap items-center gap-x-3 gap-y-2 text-sm text-zinc-600 dark:text-zinc-300">
                <ObservedBySpinto />
                <p className="max-w-3xl">
                    Each <Mono>queue:work</Mono> process with Spinto installed checks in every {interval}. One that hasn’t checked in for {missedAfter} reads Not
                    seen: it may have stopped, or be stuck in a long job.
                </p>
            </div>

            <CloudPointer cloud={cloud} heading="Laravel Cloud runs this application’s managed workers" body="Cloud’s own worker charts show its managed queue workers." />

            <TableSection label="Workers">
                {listed ? (
                    <div ref={tableArea}>
                        <ResourceTable table={table} rows={workers.workers} caption="Worker processes, most recently seen first" cells={workerCells} />
                    </div>
                ) : (
                    <EmptyState heading={table.emptyState.heading} body={table.emptyState.body} />
                )}
            </TableSection>
        </div>
    );
}
