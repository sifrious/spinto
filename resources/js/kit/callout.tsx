import { createContext, useContext } from 'react';
import type { ComponentPropsWithRef, ReactNode } from 'react';
import { Icon, type IconComponent } from './icon';
import { cn, isEmpty, type Color } from './utils';

export type CalloutVariant = 'default' | 'secondary' | 'success' | 'warning' | 'danger';

export type CalloutProps = Omit<ComponentPropsWithRef<'div'>, 'color'> & {
    variant?: CalloutVariant;
    color?: Color;
    icon?: IconComponent;
    heading?: ReactNode;
    /** Buttons or links under the text. */
    actions?: ReactNode;
};

type Palette = { box: string; icon: string; heading: string; text: string };

const palettes: Record<Color, Palette> = {
    zinc: {
        box: 'border-zinc-200 bg-white dark:border-white/10 dark:bg-white/5',
        icon: 'text-zinc-400',
        heading: 'text-zinc-800 dark:text-white',
        text: 'text-zinc-600 dark:text-zinc-300',
    },
    sky: {
        box: 'border-sky-200 bg-sky-50 dark:border-sky-400/50 dark:bg-sky-400/10',
        icon: 'text-sky-500 dark:text-sky-400',
        heading: 'text-sky-800 dark:text-sky-200',
        text: 'text-sky-800 dark:text-sky-300',
    },
    green: {
        box: 'border-green-200 bg-green-50 dark:border-green-400/50 dark:bg-green-400/10',
        icon: 'text-green-500 dark:text-green-400',
        heading: 'text-green-800 dark:text-green-200',
        text: 'text-green-800 dark:text-green-300',
    },
    amber: {
        box: 'border-amber-400 bg-amber-50 dark:border-amber-400/50 dark:bg-amber-400/10',
        icon: 'text-amber-500 dark:text-amber-400',
        heading: 'text-amber-800 dark:text-amber-200',
        text: 'text-amber-800 dark:text-amber-300',
    },
    red: {
        box: 'border-red-200 bg-red-50 dark:border-red-400/50 dark:bg-red-400/10',
        icon: 'text-red-400',
        heading: 'text-red-700 dark:text-red-200',
        text: 'text-red-700 dark:text-red-300',
    },
    indigo: {
        box: 'border-indigo-200 bg-indigo-50 dark:border-indigo-400/50 dark:bg-indigo-400/10',
        icon: 'text-indigo-500 dark:text-indigo-400',
        heading: 'text-indigo-800 dark:text-indigo-200',
        text: 'text-indigo-800 dark:text-indigo-300',
    },
};

const variantColors: Record<CalloutVariant, Color> = {
    default: 'zinc',
    secondary: 'zinc',
    success: 'green',
    warning: 'amber',
    danger: 'red',
};

const CalloutContext = createContext<Palette>(palettes.zinc);

/** A boxed note beside the content it explains: an icon, a heading, its text, and any actions. */
export function Callout({ variant = 'default', color, icon, heading, actions, className, children, ...props }: CalloutProps) {
    const palette = palettes[color ?? variantColors[variant]];

    return (
        <CalloutContext.Provider value={palette}>
            <div {...props} data-ui-callout="" className={cn('flex gap-3 rounded-lg border p-4', palette.box, className)}>
                {icon && <Icon icon={icon} variant="mini" className={cn('mt-px', palette.icon)} />}
                <div className="flex min-w-0 flex-1 flex-col gap-2">
                    {!isEmpty(heading) && <CalloutHeading>{heading}</CalloutHeading>}
                    {children}
                    {!isEmpty(actions) && <div className="mt-1 flex flex-wrap items-center gap-2">{actions}</div>}
                </div>
            </div>
        </CalloutContext.Provider>
    );
}

function CalloutHeading({ className, ...props }: ComponentPropsWithRef<'div'>) {
    const palette = useContext(CalloutContext);

    return <div {...props} data-ui-callout-heading="" className={cn('text-sm font-medium', palette.heading, className)} />;
}

function CalloutText({ className, ...props }: ComponentPropsWithRef<'div'>) {
    const palette = useContext(CalloutContext);

    return <div {...props} data-ui-callout-text="" className={cn('text-sm', palette.text, className)} />;
}

Callout.Heading = CalloutHeading;
Callout.Text = CalloutText;
