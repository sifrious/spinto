import { Tooltip } from '../../kit';
import { BoundsNotice, ReadErrorCallout, ResourceTable, useLiveReload, type Outcome } from '../../components/admin';
import { ConnectionStatus, EmptyState, Mono, PageHeader, StatusCounts } from '../../components/ui';
import type { ReadBound, Table, WorkflowDefinition } from '../../contracts/spinto';

export type WorkflowsPageProps = {
    table: Table;
    pollSeconds: number;
    rows: Outcome<{ items: WorkflowDefinition[]; bounds: ReadBound[] }>;
};

/** Each workflow the store has runs of: how many, how they ended, and the steps its runs reached. Listed as Definitions under Workflows. */
export default function WorkflowsIndex({ table, pollSeconds, rows }: WorkflowsPageProps) {
    const live = useLiveReload(['rows'], pollSeconds);

    return (
        <>
            <PageHeader
                title="Definitions"
                description="Every workflow the store has runs of. Spinto sees what ran, not your code: the steps and sleeps listed are the ones the 20 most recent runs of each workflow reached, in the order they first reached them."
                actions={<ConnectionStatus state={live.state} updatedAt={live.updatedAt} intervalSeconds={live.intervalSeconds} reason={live.reason} />}
            />

            {rows.state === 'error' ? (
                <ReadErrorCallout error={rows.error} />
            ) : (
                <div className="space-y-6">
                    <BoundsNotice bounds={rows.value.bounds} />
                    <section className="overflow-hidden rounded-xl border border-zinc-200 bg-white px-4 [--ui-bleed:1rem] dark:border-zinc-700 dark:bg-zinc-900" aria-label="Workflows">
                        {rows.value.items.length > 0 ? (
                            <ResourceTable
                                table={table}
                                rows={rows.value.items}
                                caption="Workflows, by name"
                                cells={{
                                    byStatus: (workflow) => <StatusCounts counts={workflow.byStatus} />,
                                    observedEntries: (workflow) => <ObservedSteps steps={workflow.observedEntries} />,
                                }}
                            />
                        ) : (
                            <EmptyState heading={table.emptyState.heading} body={table.emptyState.body} />
                        )}
                    </section>
                </div>
            )}
        </>
    );
}

/** Step names seen in runs, in first-reached order; the first few, and the rest on hover. */
function ObservedSteps({ steps, limit = 5 }: { steps: string[]; limit?: number }) {
    if (steps.length === 0) return <span className="text-zinc-500 dark:text-zinc-400">None observed yet</span>;

    const shown = steps.slice(0, limit);
    const rest = steps.slice(limit);

    return (
        <ol className="flex flex-wrap items-center gap-1" aria-label="Steps observed in runs">
            {shown.map((step) => (
                <li key={step}>
                    <Mono className="rounded bg-zinc-100 px-1.5 py-0.5 text-xs text-zinc-700 dark:bg-white/10 dark:text-zinc-200">{step}</Mono>
                </li>
            ))}
            {rest.length > 0 && (
                <li>
                    <Tooltip content={<span className="block max-w-72 font-mono font-normal">{rest.join(', ')}</span>}>
                        <button type="button" className="cursor-help text-xs text-zinc-500 underline decoration-dotted underline-offset-4 dark:text-zinc-400">
                            {rest.length} more
                        </button>
                    </Tooltip>
                </li>
            )}
        </ol>
    );
}
