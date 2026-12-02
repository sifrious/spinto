import type { ComponentPropsWithRef } from 'react';
import { Icon, type IconComponent, type IconVariant } from './icon';
import { cn, type Color } from './utils';

export type BadgeColor = Color;

export type BadgeProps = Omit<ComponentPropsWithRef<'span'>, 'color'> & {
    size?: 'base' | 'sm';
    color?: BadgeColor;
    icon?: IconComponent;
    iconVariant?: IconVariant;
};

/** Tinted fills with text that reaches WCAG AA on them, in both themes. */
export const badgeColors: Record<BadgeColor, string> = {
    zinc: 'bg-zinc-400/15 text-zinc-700 dark:bg-zinc-400/40 dark:text-zinc-200',
    sky: 'bg-sky-400/20 text-sky-800 dark:bg-sky-400/40 dark:text-sky-200',
    green: 'bg-green-400/20 text-green-800 dark:bg-green-400/40 dark:text-green-200',
    amber: 'bg-amber-400/25 text-amber-800 dark:bg-amber-400/40 dark:text-amber-200',
    red: 'bg-red-400/20 text-red-700 dark:bg-red-400/40 dark:text-red-200',
    indigo: 'bg-indigo-400/20 text-indigo-700 dark:bg-indigo-400/40 dark:text-indigo-200',
};

const sizes = {
    base: 'gap-1.5 px-2 py-1 text-sm',
    sm: 'gap-1 px-1.5 py-0.5 text-xs',
};

export function Badge({ size = 'base', color = 'zinc', icon, iconVariant = 'micro', className, children, ...props }: BadgeProps) {
    return (
        <span {...props} data-ui-badge="" className={cn('inline-flex w-fit items-center rounded-md font-medium whitespace-nowrap', sizes[size], badgeColors[color], className)}>
            {icon && <Icon icon={icon} variant={iconVariant} className={size === 'sm' ? 'size-3.5' : 'size-4'} />}
            {children}
        </span>
    );
}
