import { Heading, Icon as FluxIcon, Text } from '@fluxui-dev/react';
import { InboxIcon } from '@fluxui-dev/react/icons';
import type { IconComponent } from '@fluxui-dev/react';
import type { ReactNode } from 'react';
import { cn } from './cn';

export type EmptyStateProps = {
    heading: ReactNode;
    body?: ReactNode;
    icon?: IconComponent;
    /** A way forward, such as a button that clears the filters. */
    action?: ReactNode;
    className?: string;
};

/** What a list shows when it has nothing to list: why, and what to do about it. */
export function EmptyState({ heading, body, icon = InboxIcon, action, className }: EmptyStateProps) {
    return (
        <div className={cn('flex flex-col items-center px-6 py-14 text-center', className)} data-empty-state="">
            <span className="flex size-10 items-center justify-center rounded-full bg-zinc-100 text-zinc-500 dark:bg-zinc-800 dark:text-zinc-400" aria-hidden="true">
                <FluxIcon icon={icon} variant="outline" className="size-5" />
            </span>
            <Heading level={2} size="lg" className="mt-4">
                {heading}
            </Heading>
            {body && <Text className="mt-1 max-w-md text-balance">{body}</Text>}
            {action && <div className="mt-5 flex flex-wrap justify-center gap-2">{action}</div>}
        </div>
    );
}
