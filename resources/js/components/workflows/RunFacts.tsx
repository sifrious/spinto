import type { ReactNode } from 'react';
import type { ObservationFact, RunFacts as Facts, SnapshotFact } from '../../contracts/spinto';
import { formatDuration, StatusWord, withCode } from '../ui';

const observed = (fact: ObservationFact): [status: string, label: string] => {
    if (fact.availability === 'unavailable') return ['unavailable', 'Unreadable'];
    if (fact.availability === 'none') return ['none', 'Nothing recorded'];

    return {
        // A process that never loaded Spinto can't be ruled out, so complete isn't the word.
        complete: ['complete', 'No known gaps'] as [string, string],
        partial: ['partial', 'Partial'] as [string, string],
        unknown: ['unknown', 'Coverage unknown'] as [string, string],
    }[fact.completeness];
};

const read = (fact: SnapshotFact): [status: string, label: string] => {
    const ms = Date.parse(fact.readFinishedAt) - Date.parse(fact.readStartedAt);

    return {
        atomic: ['atomic', 'At one moment'] as [string, string],
        interval: ['interval', `Over ${formatDuration(ms)}`] as [string, string],
        unknown: ['unknown', 'Unknown'] as [string, string],
    }[fact.consistency];
};

const agreement = { pass: 'Agrees', fail: 'Disagrees', blocked: 'Blocked', notRun: 'Not run' };

/** The run's six facts, each with its word and why. None is worked out from another, so none stands in for another. */
function rows(facts: Facts): { key: keyof Facts; label: string; word: ReactNode; detail: string }[] {
    const { execution, evidence, observation, reconciliation, snapshot, behavior } = facts;
    const [observationStatus, observationLabel] = observed(observation);
    const [snapshotStatus, snapshotLabel] = read(snapshot);

    return [
        {
            key: 'execution',
            label: 'Execution',
            word: <StatusWord status={execution.status} activity={execution.activity} raw={execution.statusRaw} />,
            detail: `\`${execution.statusRaw}\` in the runtime's records.`,
        },
        {
            key: 'evidence',
            label: 'Completeness',
            word: <StatusWord status={evidence.completeness} />,
            detail: evidence.gaps.length === 0 ? 'Spinto read all of the run it asked for.' : evidence.gaps.map((gap) => gap.detail).join(' '),
        },
        { key: 'observation', label: 'Observation', word: <StatusWord status={observationStatus} label={observationLabel} />, detail: observation.detail },
        { key: 'reconciliation', label: 'Reconciliation', word: <StatusWord status={reconciliation.outcome} label={agreement[reconciliation.outcome]} />, detail: reconciliation.detail },
        { key: 'snapshot', label: 'Snapshot', word: <StatusWord status={snapshotStatus} label={snapshotLabel} />, detail: snapshot.detail },
        { key: 'behavior', label: 'Behaviors', word: <StatusWord status={behavior.outcome} />, detail: behavior.detail },
    ];
}

/** The six facts at a glance, and in plain words whatever the run's records are missing. */
export function RunFactsStrip({ facts }: { facts: Facts }) {
    return (
        <section aria-label="Evidence" className="rounded-xl border border-zinc-200 dark:border-zinc-700" data-run-facts>
            <dl className="grid grid-cols-2 gap-x-6 gap-y-3 px-4 py-3 text-sm sm:grid-cols-3 xl:grid-cols-6">
                {rows(facts).map((row) => (
                    <div key={row.key} className="min-w-0" data-fact={row.key}>
                        <dt className="text-xs text-zinc-500 dark:text-zinc-400">{row.label}</dt>
                        <dd className="mt-0.5">{row.word}</dd>
                    </div>
                ))}
            </dl>
            {facts.evidence.gaps.length > 0 && (
                <ul className="space-y-1 border-t border-zinc-200 px-4 py-3 text-sm text-zinc-600 dark:border-zinc-700 dark:text-zinc-300" aria-label="What is missing">
                    {facts.evidence.gaps.map((gap) => (
                        <li key={`${gap.kind}:${gap.detail}`} data-gap-kind={gap.kind}>
                            {withCode(gap.detail)}
                        </li>
                    ))}
                </ul>
            )}
        </section>
    );
}

/** The six facts with why each reads as it does, for the run's details. */
export function RunFactsList({ facts }: { facts: Facts }) {
    return (
        <dl className="space-y-3 text-sm" data-run-facts-list>
            {rows(facts).map((row) => (
                <div key={row.key} className="grid grid-cols-[1fr_auto] items-baseline gap-x-3">
                    <dt className="font-medium text-zinc-900 dark:text-white">{row.label}</dt>
                    <dd className="text-xs">{row.word}</dd>
                    <dd className="col-span-2 mt-0.5 min-w-0 text-xs break-words text-zinc-500 dark:text-zinc-400">{withCode(row.detail)}</dd>
                </div>
            ))}
        </dl>
    );
}
