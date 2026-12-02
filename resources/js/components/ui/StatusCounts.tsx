import { cn } from './cn';
import { labelFor, toneDot, toneFor } from './tone';

// Unfinished first, then how runs ended.
const order = ['running', 'waiting', 'pending', 'failed', 'completed', 'cancelled'];

const number = new Intl.NumberFormat('en');

/** Runs by status: "2 running · 14 completed · 1 failed", each with its tone's mark. */
export function StatusCounts({ counts }: { counts: Record<string, number> }) {
    const entries = Object.entries(counts)
        .filter(([, count]) => count > 0)
        .sort(([a], [b]) => (order.indexOf(a) + 1 || 99) - (order.indexOf(b) + 1 || 99));

    if (entries.length === 0) return <span className="text-zinc-500 dark:text-zinc-400">No runs</span>;

    return (
        <ul className="flex flex-wrap gap-x-3 gap-y-1">
            {entries.map(([status, count]) => (
                <li key={status} className="inline-flex items-center gap-1.5 whitespace-nowrap">
                    <span aria-hidden="true" className={cn('size-1.5 rounded-full', toneDot[toneFor(status)])} />
                    <span className="text-zinc-900 tabular-nums dark:text-white">{number.format(count)}</span>
                    <span className="text-zinc-500 dark:text-zinc-400">{labelFor(status).toLowerCase()}</span>
                </li>
            ))}
        </ul>
    );
}
