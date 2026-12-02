import { Badge, Callout, Table } from '@fluxui-dev/react';
import { BeakerIcon } from '@fluxui-dev/react/icons';
import type { EvidenceCheck, Provenance, Source } from '../../../contracts/spinto';
import { StatusBadge, Time } from '../../ui';
import { splitChecks } from '../../verification/behaviors';
import { Section } from './Section';

const sources: Record<Source, string> = {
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
 * Where every shown record came from, and Spinto's own checks that tie the page to what the runtime holds. The
 * host's expected behaviors are listed apart, by `BehaviorResults`. Fixture data says so loudly: it proves how the
 * page looks, never what the runtime does.
 */
export function EvidencePanel({ checks: all, rows }: { checks: EvidenceCheck[]; rows: ProvenanceRow[] }) {
    const checks = splitChecks(all).own;

    return (
        <Section title="Evidence">
            {hasFixture(rows, all) && (
                <Callout variant="danger" icon={BeakerIcon} heading="Fixture data" data-fixture>
                    <Callout.Text>These records come from a hand-written fixture, not a workflow store. They show how the page looks and prove nothing about the runtime.</Callout.Text>
                </Callout>
            )}
            {checks.length > 0 && (
                <ul className="space-y-2" data-checks>
                    {checks.map((check) => (
                        <li key={check.id} className="flex items-start gap-2 text-sm">
                            <StatusBadge status={check.outcome} className="shrink-0" />
                            <div className="min-w-0">
                                <p className="font-medium text-zinc-900 dark:text-white">{check.label}</p>
                                <p className="text-xs text-zinc-500 dark:text-zinc-400">{check.detail}</p>
                            </div>
                        </li>
                    ))}
                </ul>
            )}
            <Table containerClassName="-mx-1" className="text-xs" data-provenance>
                <Table.Columns>
                    <Table.Column>Record</Table.Column>
                    <Table.Column>Table</Table.Column>
                    <Table.Column>Key</Table.Column>
                    <Table.Column>Read at</Table.Column>
                    <Table.Column>Source</Table.Column>
                </Table.Columns>
                <Table.Rows>
                    {rows.map((row) => (
                        <Table.Row key={`${row.record}:${row.provenance.key ?? ''}`}>
                            <Table.Cell className="whitespace-nowrap">{row.record}</Table.Cell>
                            <Table.Cell className="font-mono whitespace-nowrap">{row.provenance.table ?? '—'}</Table.Cell>
                            <Table.Cell className="max-w-40 truncate font-mono" title={row.provenance.key ?? undefined}>
                                {row.provenance.key ?? '—'}
                            </Table.Cell>
                            <Table.Cell className="whitespace-nowrap">
                                <Time value={row.provenance.readAt} format="clock" />
                            </Table.Cell>
                            <Table.Cell>
                                {row.provenance.source === 'fixture' ? (
                                    <Badge size="sm" color="red">
                                        fixture
                                    </Badge>
                                ) : (
                                    sources[row.provenance.source]
                                )}
                            </Table.Cell>
                        </Table.Row>
                    ))}
                </Table.Rows>
            </Table>
            <p className="text-xs text-zinc-500 dark:text-zinc-400">
                Store <span className="font-mono">{rows[0]?.provenance.store ?? 'unknown'}</span>, connection{' '}
                <span className="font-mono">{rows[0]?.provenance.connection ?? 'default'}</span>. Spinto only reads these tables.
            </p>
        </Section>
    );
}
