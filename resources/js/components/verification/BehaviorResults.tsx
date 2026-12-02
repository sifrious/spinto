import type { EvidenceCheck } from '../../contracts/spinto';
import { StatusBadge, StatusWord } from '../ui';
import { Section } from '../workflows/inspector/Section';
import { behaviorSummary } from './behaviors';

/**
 * The host application's expected behaviors for a run, each with its outcome, its label, and the detail the check
 * wrote: what it expected, what it observed, and the records it compared. They sit apart from Spinto's own checks and
 * from the run's status: a check never changes the run, and the run never changes a check.
 */
export function BehaviorResults({ checks }: { checks: EvidenceCheck[] }) {
    if (checks.length === 0) return null;

    return (
        <Section title="Expected behaviors">
            <p className="text-xs text-zinc-500 dark:text-zinc-400">
                Declared by your application and checked against this run. A check never changes the run’s status, and the run’s status never changes a check.
            </p>
            <ul className="divide-y divide-zinc-200 dark:divide-zinc-700" data-behaviors="">
                {checks.map((check) => (
                    <li key={check.id} className="space-y-1.5 py-3 first:pt-0 last:pb-0" data-behavior={check.outcome}>
                        <div className="flex flex-wrap items-start justify-between gap-x-3 gap-y-1">
                            <p className="min-w-0 text-sm font-medium break-words text-zinc-900 dark:text-white">{check.label}</p>
                            <StatusBadge status={check.outcome} className="shrink-0" />
                        </div>
                        <p className="text-sm break-words text-zinc-600 dark:text-zinc-300">{check.detail}</p>
                    </li>
                ))}
            </ul>
        </Section>
    );
}

/** `1 failed · 1 blocked`, each in its outcome's tone, under a label that names the expected behaviors. */
export function BehaviorSummary({ checks, noun = true }: { checks: EvidenceCheck[]; noun?: boolean }) {
    const summary = behaviorSummary(checks, { noun });

    if (summary.length === 0) return null;

    return (
        <ul className="flex flex-wrap gap-x-3 gap-y-1" data-behavior-summary="">
            {summary.map(({ outcome, label }) => (
                <li key={outcome}>
                    <StatusWord status={outcome} label={label} />
                </li>
            ))}
        </ul>
    );
}
