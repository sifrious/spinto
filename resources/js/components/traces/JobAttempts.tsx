import { Callout } from '@fluxui-dev/react';
import { CheckCircleIcon, InformationCircleIcon } from '@fluxui-dev/react/icons';
import { usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';
import type { Known, Paginated, Table } from '../../contracts/spinto';
import { CursorPagination, ListEmpty, readTrail, ResourceTable, TableSection } from '../admin';
import { KnownValue, Mono, sentence, withCode } from '../ui';
import { TraceLinkView } from './TraceLink';
import type { JobAttempt } from './types';

/** Whether job attempts carry trace IDs, and whether those link to a trace viewer (SPEC R30, R31). */
export type TracingStatus = {
    exporter: Known<string>;
    viewer: Known<string>;
};

/** The job's name and which attempt this was: `SendInvoice · attempt 2`. */
export function AttemptName({ attempt }: { attempt: Pick<JobAttempt, 'name' | 'attempt'> }) {
    return (
        <span className="min-w-0 break-words">
            <KnownValue value={attempt.name} labels={{ unknown: 'unnamed job', unsupported: 'unnamed job' }}>
                {(name) => <Mono className="text-zinc-900 dark:text-white">{name}</Mono>}
            </KnownValue>
            <span className="text-xs whitespace-nowrap text-zinc-500 dark:text-zinc-400"> · attempt {attempt.attempt}</span>
        </span>
    );
}

/** The cells a job attempts table draws itself, by column key. */
export const attemptCells: Partial<Record<string, (row: JobAttempt) => ReactNode>> = {
    name: (row) => <AttemptName attempt={row} />,
    trace: (row) => <TraceLinkView trace={row.trace} />,
    queue: (row) => <KnownValue value={row.queue}>{(queue) => <Mono>{queue}</Mono>}</KnownValue>,
};

/**
 * Whether traces leave the application and link anywhere. Without an exporter or `SPINTO_TRACE_URL`, it says tracing
 * isn't configured and what each missing piece would add (SPEC R31); it never draws an empty trace.
 */
export function TracingCallout({ tracing }: { tracing: TracingStatus }) {
    const missing = [tracing.exporter, tracing.viewer].flatMap((known) => ('reason' in known ? [known.reason] : []));

    if (missing.length === 0) {
        return (
            <p className="flex items-start gap-2 text-sm text-zinc-600 dark:text-zinc-300" data-tracing="on">
                <CheckCircleIcon variant="micro" className="mt-0.5 size-4 shrink-0 text-green-600 dark:text-green-400" aria-hidden="true" />
                <span>
                    {tracing.exporter.state === 'value' && withCode(sentence(tracing.exporter.value))}{' '}
                    {tracing.viewer.state === 'value' && withCode(sentence(tracing.viewer.value))}
                </span>
            </p>
        );
    }

    return (
        <Callout variant="secondary" icon={InformationCircleIcon} heading="Tracing isn’t configured" data-tracing="off">
            <Callout.Text>
                Spinto still lists each job attempt its observer saw, with its outcome and duration. The spans inside an attempt live in a trace backend:
            </Callout.Text>
            <ul className="mt-1 list-disc space-y-1 ps-5 text-sm text-zinc-600 dark:text-zinc-300">
                {missing.map((reason) => (
                    <li key={reason}>{withCode(sentence(reason))}</li>
                ))}
            </ul>
            <Callout.Text>
                Export traces with OpenTelemetry (<Mono>OTEL_EXPORTER_OTLP_TRACES_ENDPOINT</Mono>), and set <Mono>SPINTO_TRACE_URL</Mono> to your trace
                viewer’s page for one trace, with <Mono>{'{trace_id}'}</Mono> where the ID goes.
            </Callout.Text>
        </Callout>
    );
}

/** Job attempts Spinto observed, newest first, each linking to its job's history, with its trace (SPEC R23, R30). */
export function JobAttemptsTable({ table, page }: { table: Table; page: Paginated<JobAttempt> }) {
    const { url } = usePage();

    return (
        <TableSection label="Job attempts">
            {page.items.length > 0 ? (
                <ResourceTable table={table} rows={page.items} caption="Job attempts, newest first" cells={attemptCells} />
            ) : (
                <ListEmpty table={table} noun="job attempts" paged={readTrail(url).cursor !== null} url={url} />
            )}
            <CursorPagination page={page} noun="job attempts" className="border-t border-zinc-800/10 pb-3 dark:border-white/15" />
        </TableSection>
    );
}
