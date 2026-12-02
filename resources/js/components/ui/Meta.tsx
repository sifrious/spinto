import type { ReactNode } from 'react';

/** One fact in a record's header, such as when a run started: a small label over its value. Use inside a `<dl>`. */
export function Meta({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div className="min-w-0">
            <dt className="text-xs text-zinc-500 dark:text-zinc-400">{label}</dt>
            <dd className="mt-0.5 text-zinc-900 dark:text-zinc-100">{children}</dd>
        </div>
    );
}
