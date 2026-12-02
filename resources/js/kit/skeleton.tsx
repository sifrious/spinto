import { createContext, useContext } from 'react';
import type { ComponentPropsWithRef } from 'react';
import { cn } from './utils';

type Animate = 'pulse' | 'none';

const SkeletonContext = createContext<Animate>('none');

/** A grey placeholder in the shape of content that is still loading. */
export function Skeleton({ animate, className, ...props }: ComponentPropsWithRef<'div'> & { animate?: Animate }) {
    const inherited = useContext(SkeletonContext);

    return <div aria-hidden="true" {...props} data-ui-skeleton="" className={cn('rounded-md bg-zinc-800/10 dark:bg-white/10', (animate ?? inherited) === 'pulse' && 'animate-pulse', className)} />;
}

function SkeletonGroup({ animate = 'none', ...props }: ComponentPropsWithRef<'div'> & { animate?: Animate }) {
    return (
        <SkeletonContext.Provider value={animate}>
            <div {...props} />
        </SkeletonContext.Provider>
    );
}

/** A placeholder line of text: one line's height, with a thinner bar inside. */
function SkeletonLine({ className, ...props }: ComponentPropsWithRef<'div'>) {
    return (
        <div aria-hidden="true" {...props} className={cn('flex h-5 w-full items-center', className)}>
            <Skeleton className="h-3 w-full rounded-sm" />
        </div>
    );
}

Skeleton.Group = SkeletonGroup;
Skeleton.Line = SkeletonLine;
