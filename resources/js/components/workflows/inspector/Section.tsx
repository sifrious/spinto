import { createContext, use, type ReactNode } from 'react';

const Level = createContext<2 | 3>(3);

/** Sections inside rank their titles at `level`: 3 inside an inspector, under its h2, and 2 directly under a page's h1. */
export function SectionLevel({ level, children }: { level: 2 | 3; children: ReactNode }) {
    return <Level value={level}>{children}</Level>;
}

/** A titled part of an inspector or a detail page. Sections sit flat on the panel, divided by space, never nested cards. */
export function Section({ title, aside, children, id }: { title: string; aside?: ReactNode; children: ReactNode; id?: string }) {
    const Title = use(Level) === 2 ? 'h2' : 'h3';

    return (
        <section className="space-y-3" aria-labelledby={id}>
            <div className="flex min-h-6 items-center justify-between gap-2">
                <Title id={id} className="text-xs font-medium tracking-wide text-zinc-500 uppercase dark:text-zinc-400">
                    {title}
                </Title>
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
