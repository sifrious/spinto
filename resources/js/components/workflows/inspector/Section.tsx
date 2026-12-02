import type { ReactNode } from 'react';

/** A titled part of the inspector. Sections sit flat on the panel, divided by space, never nested cards. */
export function Section({ title, aside, children, id }: { title: string; aside?: ReactNode; children: ReactNode; id?: string }) {
    return (
        <section className="space-y-3" aria-labelledby={id}>
            <div className="flex min-h-6 items-center justify-between gap-2">
                <h3 id={id} className="text-xs font-medium tracking-wide text-zinc-500 uppercase dark:text-zinc-400">
                    {title}
                </h3>
                {aside}
            </div>
            {children}
        </section>
    );
}

export function Facts({ children }: { children: ReactNode }) {
    return <dl className="grid grid-cols-[minmax(6.5rem,auto)_minmax(0,1fr)] gap-x-4 gap-y-2.5 text-sm">{children}</dl>;
}

export function Fact({ label, children, note }: { label: string; children: ReactNode; note?: ReactNode }) {
    return (
        <>
            <dt className="text-zinc-500 dark:text-zinc-400">{label}</dt>
            <dd className="min-w-0 text-zinc-900 dark:text-zinc-100">
                {children}
                {note && <p className="mt-1 text-xs text-zinc-500 dark:text-zinc-400">{note}</p>}
            </dd>
        </>
    );
}
