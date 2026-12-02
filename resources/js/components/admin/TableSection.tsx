import type { ReactNode } from 'react';
import { cn } from '../ui';

/** The frame a resource table sits in: a bordered box the table bleeds to the edges of. */
export function TableSection({ label, children, className }: { label: string; children: ReactNode; className?: string }) {
    return (
        <section className={cn('overflow-hidden rounded-xl border border-zinc-200 bg-white px-4 [--flux-bleed:1rem] dark:border-zinc-700 dark:bg-zinc-900', className)} aria-label={label}>
            {children}
        </section>
    );
}
