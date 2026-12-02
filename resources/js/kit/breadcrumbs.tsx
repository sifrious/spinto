import type { ComponentPropsWithRef, ReactNode } from 'react';
import { ChevronRightIcon } from './icons';
import { Anchor } from './link';
import { cn } from './utils';

export function Breadcrumbs({ className, children, ...props }: ComponentPropsWithRef<'nav'>) {
    return (
        <nav aria-label="Breadcrumb" {...props} data-ui-breadcrumbs="" className={className}>
            <ol className="flex flex-wrap items-center">{children}</ol>
        </nav>
    );
}

/** One step back up the trail. The last item, without an `href`, is the page itself. */
function BreadcrumbsItem({ href, className, children }: { href?: string; className?: string; children: ReactNode }) {
    return (
        <li className="group/crumb flex min-w-0 items-center text-sm font-medium">
            {href ? (
                <Anchor href={href} className={cn('text-zinc-800 hover:underline hover:decoration-zinc-800/20 hover:underline-offset-4 dark:text-white', className)}>
                    {children}
                </Anchor>
            ) : (
                <span aria-current="page" className={cn('min-w-0 truncate text-zinc-500 dark:text-zinc-400', className)}>
                    {children}
                </span>
            )}
            <ChevronRightIcon variant="mini" className="mx-1 text-zinc-300 group-last/crumb:hidden dark:text-white/50 rtl:rotate-180" />
        </li>
    );
}

Breadcrumbs.Item = BreadcrumbsItem;
