import { Checkbox as BaseCheckbox } from '@base-ui/react/checkbox';
import { CheckboxGroup as BaseCheckboxGroup } from '@base-ui/react/checkbox-group';
import { Radio as BaseRadio } from '@base-ui/react/radio';
import { RadioGroup as BaseRadioGroup } from '@base-ui/react/radio-group';
import { createContext, useContext, useId } from 'react';
import type { ChangeEvent, ComponentPropsWithRef, ReactNode } from 'react';
import { Icon, type IconComponent } from './icon';
import { CheckIcon, ChevronDownIcon } from './icons';
import { cn, isEmpty } from './utils';

type Size = 'base' | 'sm' | 'xs';

const labelClasses = 'text-sm font-medium text-zinc-800 select-none dark:text-white';
const descriptionClasses = 'text-sm text-zinc-500 dark:text-white/60';

/** A control with its label above it, joined by id so the label names the control. */
function Field({ id, label, children }: { id: string; label?: ReactNode; children: ReactNode }) {
    if (isEmpty(label)) return <>{children}</>;

    return (
        <div className="flex min-w-0 flex-col gap-2" data-ui-field="">
            <label htmlFor={id} className={labelClasses}>
                {label}
            </label>
            {children}
        </div>
    );
}

const controlSizes: Record<Size, string> = {
    base: 'h-10 rounded-lg text-base sm:text-sm',
    sm: 'h-8 rounded-md text-sm',
    xs: 'h-6 rounded-md text-xs',
};

const controlClasses =
    'block w-full appearance-none border border-zinc-200 border-b-zinc-300/80 bg-white text-zinc-700 shadow-xs ' +
    'placeholder:text-zinc-400 disabled:text-zinc-500 disabled:shadow-none ' +
    'dark:border-white/10 dark:bg-white/10 dark:text-zinc-300 dark:placeholder:text-zinc-400';

export type InputProps = Omit<ComponentPropsWithRef<'input'>, 'size'> & {
    size?: Size;
    label?: ReactNode;
    /** An icon inside the field, before the text. */
    icon?: IconComponent;
};

export function Input({ size = 'base', label, icon, id, className, ...props }: InputProps) {
    const fallback = useId();
    const inputId = id ?? fallback;

    return (
        <Field id={inputId} label={label}>
            <div className="relative w-full" data-ui-input="">
                {icon && (
                    <span className="pointer-events-none absolute inset-y-0 start-0 flex items-center ps-3 text-zinc-400 dark:text-white/60">
                        <Icon icon={icon} variant="micro" />
                    </span>
                )}
                <input {...props} id={inputId} data-ui-control="" className={cn(controlClasses, controlSizes[size], icon ? 'ps-9' : 'ps-3', 'pe-3', className)} />
            </div>
        </Field>
    );
}

export type SelectProps = Omit<ComponentPropsWithRef<'select'>, 'size' | 'value' | 'onChange'> & {
    size?: Size;
    label?: ReactNode;
    value?: string;
    onChange?: (event: ChangeEvent<HTMLSelectElement>) => void;
    /** Called with the chosen option's value on every change. */
    onValueChange?: (value: string) => void;
};

/** The browser's own select, styled to match the other fields. */
export function Select({ size = 'base', label, id, className, onChange, onValueChange, children, ...props }: SelectProps) {
    const fallback = useId();
    const selectId = id ?? fallback;

    return (
        <Field id={selectId} label={label}>
            <div className="relative w-full" data-ui-select="">
                <select
                    {...props}
                    id={selectId}
                    data-ui-control=""
                    onChange={(event) => {
                        onChange?.(event);
                        onValueChange?.(event.currentTarget.value);
                    }}
                    className={cn(controlClasses, controlSizes[size], 'ps-3 pe-9 dark:[&_option]:bg-zinc-700 dark:[&_option]:text-white', className)}
                >
                    {children}
                </select>
                <span className="pointer-events-none absolute inset-y-0 end-0 flex items-center pe-2.5 text-zinc-400 dark:text-white/60">
                    <ChevronDownIcon variant="micro" />
                </span>
            </div>
        </Field>
    );
}

Select.Option = function SelectOption(props: ComponentPropsWithRef<'option'>) {
    return <option {...props} />;
};

type RadioVariant = 'default' | 'cards' | 'segmented';

const RadioContext = createContext<{ variant: RadioVariant; size: Size }>({ variant: 'default', size: 'base' });

export type RadioGroupProps = Omit<ComponentPropsWithRef<'div'>, 'onChange' | 'defaultValue'> & {
    value?: string;
    onValueChange?: (value: unknown) => void;
    variant?: RadioVariant;
    size?: Size;
    label?: ReactNode;
};

function RadioGroup({ value, onValueChange, variant = 'default', size = 'base', label, className, children, ...props }: RadioGroupProps) {
    const labelId = useId();

    const group = (
        <BaseRadioGroup
            {...(props as Record<string, unknown>)}
            value={value}
            onValueChange={(next) => onValueChange?.(next)}
            aria-labelledby={isEmpty(label) ? props['aria-labelledby'] : labelId}
            data-ui-radio-group={variant}
            className={cn(
                variant === 'segmented' && 'inline-flex rounded-lg bg-zinc-800/5 p-[3px] dark:bg-white/10',
                variant === 'segmented' && (size === 'sm' ? 'h-8' : 'h-10'),
                variant === 'default' && 'flex flex-col gap-3',
                className,
            )}
        >
            <RadioContext.Provider value={{ variant, size }}>{children}</RadioContext.Provider>
        </BaseRadioGroup>
    );

    if (isEmpty(label)) return group;

    return (
        <div className="flex flex-col gap-3">
            <div id={labelId} className={labelClasses}>
                {label}
            </div>
            {group}
        </div>
    );
}

export type RadioProps = {
    value: string;
    label?: ReactNode;
    description?: ReactNode;
    icon?: IconComponent;
    className?: string;
    children?: ReactNode;
};

/** One choice in a Radio.Group: a dot with a label, a card, or a segment, as the group's `variant` says. */
export function Radio({ value, label, description, icon, className, children }: RadioProps) {
    const { variant, size } = useContext(RadioContext);
    const labelId = useId();
    const descriptionId = useId();
    const described = isEmpty(description) ? undefined : descriptionId;

    if (variant === 'segmented') {
        return (
            <BaseRadio.Root
                value={value}
                data-ui-radio=""
                className={cn(
                    'flex flex-1 cursor-pointer items-center justify-center gap-2 rounded-md px-3 font-medium whitespace-nowrap text-zinc-600 dark:text-white/70',
                    size === 'sm' ? 'text-sm' : 'text-sm',
                    'hover:text-zinc-800 dark:hover:text-white',
                    'data-checked:bg-white data-checked:text-zinc-800 data-checked:shadow-xs dark:data-checked:bg-white/20 dark:data-checked:text-white',
                    className,
                )}
            >
                {icon && <Icon icon={icon} variant="micro" />}
                {label}
                {children}
            </BaseRadio.Root>
        );
    }

    const dot = (
        <span
            aria-hidden="true"
            className="mt-0.5 flex size-[1.125rem] shrink-0 items-center justify-center rounded-full border border-zinc-300 bg-white shadow-xs dark:border-white/10 dark:bg-white/10 [[data-checked]_&]:border-transparent [[data-checked]_&]:bg-(--color-accent)"
        >
            <span className="size-2 rounded-full bg-transparent [[data-checked]_&]:bg-(--color-accent-foreground)" />
        </span>
    );

    const text = (
        <span className="flex min-w-0 flex-col gap-1">
            {!isEmpty(label) && (
                <span id={labelId} className={labelClasses}>
                    {label}
                </span>
            )}
            {described && (
                <span id={descriptionId} className={descriptionClasses}>
                    {description}
                </span>
            )}
            {children}
        </span>
    );

    return (
        <BaseRadio.Root
            value={value}
            aria-labelledby={isEmpty(label) ? undefined : labelId}
            aria-describedby={described}
            data-ui-radio=""
            className={cn(
                'flex cursor-pointer items-start gap-3 text-start',
                variant === 'cards' &&
                    'rounded-lg border border-zinc-200 bg-white p-4 shadow-xs data-checked:border-(--color-accent) data-checked:ring-1 data-checked:ring-(--color-accent) dark:border-white/10 dark:bg-white/10',
                className,
            )}
        >
            {dot}
            {text}
        </BaseRadio.Root>
    );
}

Radio.Group = RadioGroup;

export type CheckboxGroupProps = Omit<ComponentPropsWithRef<'div'>, 'onChange' | 'defaultValue'> & {
    value?: string[];
    onValueChange?: (value: string[]) => void;
    label?: ReactNode;
};

function CheckboxGroup({ value, onValueChange, label, className, children, ...props }: CheckboxGroupProps) {
    const labelId = useId();

    return (
        <div className="flex flex-col gap-3">
            {!isEmpty(label) && (
                <div id={labelId} className={labelClasses}>
                    {label}
                </div>
            )}
            <BaseCheckboxGroup
                {...(props as Record<string, unknown>)}
                value={value}
                onValueChange={(next) => onValueChange?.(next)}
                aria-labelledby={isEmpty(label) ? undefined : labelId}
                data-ui-checkbox-group=""
                className={className}
            >
                {children}
            </BaseCheckboxGroup>
        </div>
    );
}

export type CheckboxProps = { value: string; label?: ReactNode; description?: ReactNode; className?: string };

export function Checkbox({ value, label, description, className }: CheckboxProps) {
    const labelId = useId();
    const descriptionId = useId();
    const described = isEmpty(description) ? undefined : descriptionId;

    return (
        <BaseCheckbox.Root
            value={value}
            aria-labelledby={isEmpty(label) ? undefined : labelId}
            aria-describedby={described}
            data-ui-checkbox=""
            className={cn('group/checkbox flex cursor-pointer items-start gap-3 text-start', className)}
        >
            <span
                aria-hidden="true"
                className="mt-0.5 flex size-[1.125rem] shrink-0 items-center justify-center rounded-[.3rem] border border-zinc-300 bg-white shadow-xs group-data-checked/checkbox:border-transparent group-data-checked/checkbox:bg-(--color-accent) dark:border-white/10 dark:bg-white/10"
            >
                <BaseCheckbox.Indicator className="text-(--color-accent-foreground)">
                    <CheckIcon variant="micro" className="size-3.5" />
                </BaseCheckbox.Indicator>
            </span>
            <span className="flex min-w-0 flex-col gap-1">
                {!isEmpty(label) && (
                    <span id={labelId} className={labelClasses}>
                        {label}
                    </span>
                )}
                {described && (
                    <span id={descriptionId} className={descriptionClasses}>
                        {description}
                    </span>
                )}
            </span>
        </BaseCheckbox.Root>
    );
}

Checkbox.Group = CheckboxGroup;
