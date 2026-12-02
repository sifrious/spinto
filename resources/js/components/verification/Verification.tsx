import { Heading, Text } from '@fluxui-dev/react';
import { Link } from '@inertiajs/react';
import type { BehaviorRun, WorkflowBehaviors } from '../../contracts/spinto';
import { TableSection } from '../admin';
import { KnownValue, Mono, StatusBadge, StatusWord, Time, cn, shorten } from '../ui';
import { BehaviorSummary } from './BehaviorResults';

const cell = 'px-2 py-2.5 text-start align-top max-sm:flex max-sm:items-baseline max-sm:justify-between max-sm:gap-3 max-sm:px-0 max-sm:py-1';
const header = 'px-2 pb-2 text-start align-bottom text-xs font-medium text-zinc-500 dark:text-zinc-400';

/** A run's result for one behavior, linking to the run, where the check's detail sits beside its evidence. */
function Result({ run, href, check }: { run: BehaviorRun; href: string; check: BehaviorRun['checks'][number] | undefined }) {
    if (!check) return <span className="text-zinc-500 dark:text-zinc-400">not checked</span>;

    return (
        <Link href={href} title={check.detail} className="rounded-sm underline-offset-4 hover:underline" data-result={check.outcome}>
            <StatusWord status={check.outcome} />
            <span className="sr-only">, run {shorten(run.run.id)}</span>
        </Link>
    );
}

/**
 * One workflow's declared behaviors on its newest finished runs: how often each passed, then every run with each
 * behavior's result (SPEC R40, R41, R42). Each result links to its run, whose page shows what the check expected, what it
 * observed and the records it compared. Below 640px each run is a card of its own.
 */
export function WorkflowResults({ results, base, window }: { results: WorkflowBehaviors; base: string; window: number }) {
    const runHref = (run: BehaviorRun) => `${base}/runs/${encodeURIComponent(run.run.id)}`;
    const id = `workflow-${results.workflow.replace(/[^a-zA-Z0-9_-]/g, '-')}`;

    return (
        <section aria-labelledby={id} className="space-y-4" data-workflow={results.workflow}>
            <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
                <Heading id={id} size="lg" level={2}>
                    <Mono>{results.workflow}</Mono>
                </Heading>
                <Link href={`${base}/runs?workflow=${encodeURIComponent(results.workflow)}`} className="text-sm text-zinc-600 underline-offset-4 hover:underline dark:text-zinc-300">
                    All runs of {results.workflow}
                </Link>
            </div>

            <ul className="grid gap-3 sm:grid-cols-2" aria-label="Each behavior on these runs">
                {results.behaviors.map((label, index) => (
                    <li key={label} className="space-y-1.5 rounded-lg border border-zinc-200 p-3 text-sm dark:border-zinc-700">
                        <p className="font-medium break-words text-zinc-900 dark:text-white">{label}</p>
                        <BehaviorSummary checks={results.runs.flatMap((run) => (run.checks[index] ? [run.checks[index]] : []))} noun={false} />
                    </li>
                ))}
            </ul>

            <TableSection label={`Finished runs of ${results.workflow}`}>
                {results.runs.length === 0 ? (
                    <p className="py-6 text-center text-sm text-zinc-500 dark:text-zinc-400">No run of this workflow has finished yet, so nothing has been checked.</p>
                ) : (
                    <table className="w-full text-sm max-sm:block">
                        <caption className="sr-only">
                            {results.workflow}: its {results.runs.length} newest finished runs, newest first, with each behavior’s result
                        </caption>
                        <thead className="max-sm:sr-only">
                            <tr>
                                <th scope="col" className={cn(header, 'pt-3')}>
                                    Run
                                </th>
                                <th scope="col" className={cn(header, 'pt-3')}>
                                    Finished
                                </th>
                                {results.behaviors.map((label) => (
                                    <th key={label} scope="col" className={cn(header, 'pt-3')}>
                                        {label}
                                    </th>
                                ))}
                            </tr>
                        </thead>
                        <tbody className="divide-y divide-zinc-100 max-sm:block dark:divide-white/5">
                            {results.runs.map((run) => (
                                <tr key={run.run.id} className="max-sm:block max-sm:py-2" data-run={run.run.id}>
                                    <th scope="row" className={cn(cell, 'font-normal')}>
                                        <span className="inline-flex flex-wrap items-center gap-2">
                                            <Link href={runHref(run)} className="font-mono text-[0.8125rem] text-zinc-900 underline-offset-4 hover:underline dark:text-white">
                                                {shorten(run.run.id)}
                                            </Link>
                                            <StatusBadge status={run.run.status} activity={run.run.activity} raw={run.run.statusRaw} />
                                        </span>
                                    </th>
                                    <td className={cn(cell, 'text-zinc-600 dark:text-zinc-300')}>
                                        <span aria-hidden="true" className="text-xs text-zinc-500 sm:hidden dark:text-zinc-400">
                                            Finished
                                        </span>
                                        <KnownValue value={run.run.finishedAt}>{(at) => <Time value={at} />}</KnownValue>
                                    </td>
                                    {results.behaviors.map((label, index) => (
                                        <td key={label} className={cell}>
                                            <span aria-hidden="true" className="min-w-0 text-xs break-words text-zinc-500 sm:hidden dark:text-zinc-400">
                                                {label}
                                            </span>
                                            <Result run={run} href={runHref(run)} check={run.checks[index]} />
                                        </td>
                                    ))}
                                </tr>
                            ))}
                        </tbody>
                    </table>
                )}
            </TableSection>
            {results.runs.length === window && (
                <Text size="sm" className="text-zinc-500 dark:text-zinc-400">
                    Older finished runs aren’t checked here. Each run’s page shows its own results.
                </Text>
            )}
        </section>
    );
}
