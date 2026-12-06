import { Badge, Callout } from '../../../kit';
import { BeakerIcon } from '../../../kit/icons';
import type { EvidenceCheck, Provenance, RunFacts, Source } from '../../../contracts/spinto';
import { StatusBadge, Time, withCode } from '../../ui';
import { splitChecks } from '../../verification/behaviors';
import { RunFactsList } from '../RunFacts';
import { Section } from './Section';

/** Where a record came from, in words. */
export const sources: Record<Source, string> = {
    workflowStore: 'workflow store',
    runtimeApi: 'runtime API',
    derived: 'derived',
    fixture: 'fixture',
    observation: 'observed by Spinto',
    queueStore: 'queue tables',
};

export interface ProvenanceRow {
    record: string;
    provenance: Provenance;
}

export function hasFixture(rows: ProvenanceRow[], checks: EvidenceCheck[]): boolean {
    return rows.some((row) => row.provenance.source === 'fixture') || checks.some((check) => check.source === 'fixture');
}

/**
 * The run's facts, where every shown record came from, and Spinto's own checks that tie the page to what the runtime holds. The
 * host's expected behaviors are listed apart, by `BehaviorResults`. Fixture data says so loudly: it proves how the
 * page looks, never what the runtime does.
 */
export function EvidencePanel({ facts, checks: all, rows }: { facts?: RunFacts; checks: EvidenceCheck[]; rows: ProvenanceRow[] }) {
    const checks = splitChecks(all).own;

    return (
        <Section title="Evidence">
            {hasFixture(rows, all) && (
                <Callout variant="danger" icon={BeakerIcon} heading="Fixture data" data-fixture>
                    <Callout.Text>These records come from a hand-written fixture, not a workflow store. They show how the page looks and prove nothing about the runtime.</Callout.Text>
                </Callout>
            )}
            {facts && <RunFactsList facts={facts} />}
            {checks.length > 0 && (
                <ul className="space-y-2" data-checks>
                    {checks.map((check) => (
                        <li key={check.id} className="flex items-start gap-2 text-sm">
                            <StatusBadge status={check.outcome} className="shrink-0" />
                            <div className="min-w-0">
                                <p className="font-medium text-zinc-900 dark:text-white">{check.label}</p>
                                <p className="text-xs text-zinc-500 dark:text-zinc-400">{withCode(check.detail)}</p>
                            </div>
                        </li>
                    ))}
                </ul>
            )}
            {/* A list, not a table: it fits the narrow inspector without a box that scrolls sideways. */}
            <ul className="divide-y divide-zinc-100 text-xs dark:divide-white/5" aria-label="Where each record was read" data-provenance>
                {rows.map((row) => (
                    <li key={`${row.record}:${row.provenance.key ?? ''}`} className="py-2 first:pt-0 last:pb-0">
                        <div className="flex items-baseline justify-between gap-3">
                            <span className="font-medium text-zinc-900 dark:text-white">{row.record}</span>
                            {row.provenance.source === 'fixture' ? (
                                <Badge size="sm" color="red">
                                    fixture
                                </Badge>
                            ) : (
                                <span className="shrink-0 text-zinc-500 dark:text-zinc-400">{sources[row.provenance.source]}</span>
                            )}
                        </div>
                        <dl className="mt-1 grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-0.5">
                            <dt className="text-zinc-500 dark:text-zinc-400">Table</dt>
                            <dd className="truncate font-mono text-zinc-700 dark:text-zinc-200">{row.provenance.table ?? '—'}</dd>
                            <dt className="text-zinc-500 dark:text-zinc-400">Key</dt>
                            <dd className="truncate font-mono text-zinc-700 dark:text-zinc-200" title={row.provenance.key ?? undefined}>
                                {row.provenance.key ?? '—'}
                            </dd>
                            <dt className="text-zinc-500 dark:text-zinc-400">Read at</dt>
                            <dd className="text-zinc-700 dark:text-zinc-200">
                                <Time value={row.provenance.readAt} format="clock" />
                            </dd>
                        </dl>
                    </li>
                ))}
            </ul>
            <p className="text-xs text-zinc-500 dark:text-zinc-400">
                Store <span className="font-mono">{rows[0]?.provenance.store ?? 'unknown'}</span>, connection{' '}
                <span className="font-mono">{rows[0]?.provenance.connection ?? 'default'}</span>. Spinto only reads these tables.
            </p>
        </Section>
    );
}
