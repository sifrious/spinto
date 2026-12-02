import type { ComponentPropsWithRef } from 'react';
import { cn } from './utils';

export type HeadingProps = ComponentPropsWithRef<'h2'> & {
    /** Renders an `<h1>` to `<h6>`. Without it the heading is a `<div>`, styled the same. */
    level?: 1 | 2 | 3 | 4 | 5 | 6;
    size?: 'base' | 'lg' | 'xl';
};

const headingSizes = {
    base: 'text-sm',
    lg: 'text-base',
    xl: 'text-2xl [&:has(+[data-ui-subheading])]:mb-2',
};

export function Heading({ level, size = 'base', className, ...props }: HeadingProps) {
    const Tag = level ? (`h${level}` as const) : 'div';

    return <Tag {...props} data-ui-heading="" className={cn('font-medium text-zinc-800 dark:text-white', headingSizes[size], className)} />;
}

export type TextProps = ComponentPropsWithRef<'p'> & { size?: 'sm' | 'base' | 'lg' };

const textSizes = { sm: 'text-xs', base: 'text-sm', lg: 'text-base' };

export function Text({ size = 'base', className, ...props }: TextProps) {
    return <p {...props} data-ui-text="" className={cn('text-zinc-500 dark:text-white/70', textSizes[size], className)} />;
}
