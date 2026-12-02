import type { ComponentPropsWithRef, ReactNode } from 'react';
import { Icon, type IconComponent, type IconVariant } from './icon';
import { Anchor } from './link';
import { withTooltip } from './tooltip';
import { cn } from './utils';

export type ButtonVariant = 'outline' | 'primary' | 'filled' | 'danger' | 'ghost' | 'subtle';
export type ButtonSize = 'base' | 'sm' | 'xs';

type OwnProps = {
    variant?: ButtonVariant;
    size?: ButtonSize;
    /** Equal width and height, for a button that shows only an icon. Defaults to true when there are no children. */
    square?: boolean;
    icon?: IconComponent;
    iconTrailing?: IconComponent;
    iconVariant?: IconVariant;
    /** Pulls a ghost or subtle button out by its padding on one side, so its icon lines up with the content around it. */
    inset?: 'left' | 'right';
    /** A hint on hover and focus. On a button without text it is also the button's name. */
    tooltip?: ReactNode;
};

export type ButtonProps = OwnProps &
    ((ComponentPropsWithRef<'button'> & { href?: undefined; download?: undefined; target?: undefined; rel?: undefined }) | (ComponentPropsWithRef<'a'> & { href: string; disabled?: boolean }));

const sizes: Record<ButtonSize, string> = {
    base: 'h-10 gap-2 rounded-lg px-4 text-sm',
    sm: 'h-8 gap-1.5 rounded-md px-3 text-sm',
    xs: 'h-6 gap-1 rounded-md px-2 text-xs',
};

const squares: Record<ButtonSize, string> = {
    base: 'size-10 px-0',
    sm: 'size-8 px-0',
    xs: 'size-6 px-0',
};

const insets: Record<ButtonSize, Record<'left' | 'right', string>> = {
    base: { left: '-ms-2.5', right: '-me-2.5' },
    sm: { left: '-ms-1.5', right: '-me-1.5' },
    xs: { left: '-ms-1', right: '-me-1' },
};

const variants: Record<ButtonVariant, string> = {
    outline:
        'border border-zinc-200 border-b-zinc-300/80 bg-white text-zinc-800 shadow-xs hover:bg-zinc-50 ' +
        'dark:border-zinc-600 dark:bg-zinc-700 dark:text-white dark:hover:bg-zinc-600/75',
    primary:
        'border border-black/10 bg-(--color-accent) text-(--color-accent-foreground) shadow-[inset_0_1px_--theme(--color-white/0.2)] ' +
        'hover:bg-[color-mix(in_oklab,var(--color-accent),transparent_10%)] dark:border-0',
    filled: 'bg-zinc-800/5 text-zinc-800 hover:bg-zinc-800/10 dark:bg-white/10 dark:text-white dark:hover:bg-white/20',
    danger: 'border border-black/10 bg-red-600 text-white shadow-[inset_0_1px_--theme(--color-white/0.2)] hover:bg-red-700 dark:border-0 dark:bg-red-500 dark:hover:bg-red-600',
    ghost: 'bg-transparent text-zinc-800 hover:bg-zinc-800/5 dark:text-white dark:hover:bg-white/15',
    subtle: 'bg-transparent text-zinc-500 hover:bg-zinc-800/5 hover:text-zinc-800 dark:text-zinc-400 dark:hover:bg-white/15 dark:hover:text-white',
};

/** A button, or a link that looks like one when it has an `href`. */
export function Button(allProps: ButtonProps) {
    const { variant = 'outline', size = 'base', square, icon, iconTrailing, iconVariant, inset, tooltip, className, children, ...props } = allProps;
    const isSquare = square ?? (children === undefined || children === null || children === false);
    const shownVariant = iconVariant ?? (isSquare && size !== 'xs' ? 'mini' : 'micro');

    const classes = cn(
        'relative inline-flex shrink-0 cursor-pointer items-center justify-center font-medium whitespace-nowrap',
        'disabled:pointer-events-none disabled:cursor-default disabled:opacity-50 disabled:shadow-none',
        'aria-disabled:cursor-default',
        sizes[size],
        isSquare && squares[size],
        variants[variant],
        inset && (variant === 'ghost' || variant === 'subtle') && insets[size][inset],
        className,
    );

    const content = (
        <>
            {icon && <Icon icon={icon} variant={shownVariant} />}
            {children}
            {iconTrailing && <Icon icon={iconTrailing} variant={shownVariant} />}
        </>
    );

    const shared = { 'data-ui-button': '', 'data-ui-button-square': isSquare ? '' : undefined };

    if (props.href !== undefined) {
        const { disabled, ...anchor } = props as ComponentPropsWithRef<'a'> & { href: string; disabled?: boolean };

        return withTooltip(
            <Anchor {...anchor} {...shared} aria-disabled={disabled ? true : anchor['aria-disabled']} className={classes}>
                {content}
            </Anchor>,
            tooltip,
        );
    }

    const { type, ...button } = props as ComponentPropsWithRef<'button'>;

    return withTooltip(
        <button type={type ?? 'button'} {...button} {...shared} className={classes}>
            {content}
        </button>,
        tooltip,
    );
}
