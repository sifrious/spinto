import { Tooltip as BaseTooltip } from '@base-ui/react/tooltip';
import { isValidElement, useEffect, useId, useRef, useState } from 'react';
import type { ReactElement, ReactNode } from 'react';
import { cn, isEmpty } from './utils';

export type TooltipProps = {
    /** The element the tooltip describes. It must take a ref and spread the props it gets onto its element. */
    children: ReactNode;
    /** What the tooltip says. Without it the child renders on its own. */
    content?: ReactNode;
    position?: 'top' | 'right' | 'bottom' | 'left';
    disabled?: boolean;
};

/**
 * A hint on hover and focus, built on Base UI's Tooltip. It describes a trigger that has its own text, and names one
 * that has none, such as an icon button, so a screen reader hears it either way.
 */
export function Tooltip({ children, content, position = 'top', disabled }: TooltipProps) {
    const id = useId();
    const trigger = useRef<HTMLButtonElement>(null);
    const [hasText, setHasText] = useState(true);

    useEffect(() => {
        setHasText((trigger.current?.textContent ?? '').trim() !== '');
    });

    if (isEmpty(content) || !isValidElement(children)) return <>{children}</>;

    const aria = hasText ? (disabled ? {} : { 'aria-describedby': id }) : { 'aria-labelledby': id };

    return (
        <BaseTooltip.Root disabled={disabled}>
            <BaseTooltip.Trigger ref={trigger} render={children as ReactElement<Record<string, unknown>>} delay={0} closeDelay={0} {...aria} data-ui-tooltip="" />
            <BaseTooltip.Portal keepMounted>
                <BaseTooltip.Positioner side={position} sideOffset={5} className="z-50">
                    <BaseTooltip.Popup
                        id={id}
                        role="tooltip"
                        aria-hidden
                        data-ui-tooltip-content=""
                        className={cn(
                            'relative rounded-md bg-zinc-800 px-2.5 py-2 text-xs font-medium text-white',
                            'dark:border dark:border-white/10 dark:bg-zinc-700',
                            'transition-opacity duration-100 data-ending-style:opacity-0 data-starting-style:opacity-0',
                        )}
                    >
                        {content}
                    </BaseTooltip.Popup>
                </BaseTooltip.Positioner>
            </BaseTooltip.Portal>
        </BaseTooltip.Root>
    );
}

/** Wraps `trigger` in a Tooltip when `tooltip` has something to say. */
export function withTooltip(trigger: ReactElement, tooltip: ReactNode): ReactElement {
    return isEmpty(tooltip) ? trigger : <Tooltip content={tooltip}>{trigger}</Tooltip>;
}
