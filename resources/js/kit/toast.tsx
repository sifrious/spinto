import { Toast } from '@base-ui/react/toast';
import { isValidElement } from 'react';
import type { ReactNode } from 'react';
import { CheckCircleIcon, ExclamationTriangleIcon, XMarkIcon } from './icons';
import { cn } from './utils';

export type ToastVariant = 'success' | 'warning' | 'danger';

export type ToastOptions = { heading?: ReactNode; text?: ReactNode; variant?: ToastVariant; duration?: number };

/** The toasts on screen, shared by `toast()` and the Toaster that UiProvider renders. */
export const toasts = Toast.createToastManager();

const isText = (value: unknown) => typeof value === 'string' || typeof value === 'number' || isValidElement(value);

/**
 * Shows a short message in the corner: `toast('Copied')`, `toast('Copy failed', 'Select the text and copy it.')`, or
 * `toast({ heading, text, variant })`. It closes by itself after five seconds.
 */
export function toast(options: ToastOptions): void;
export function toast(text: ReactNode, options?: ToastOptions): void;
export function toast(heading: ReactNode, text: ReactNode, options?: ToastOptions): void;
export function toast(...params: unknown[]): void {
    if (typeof window === 'undefined') return;

    const options: ToastOptions = {};

    if (isText(params[0])) options.text = params.shift() as ReactNode;
    if (isText(params[0])) {
        options.heading = options.text;
        options.text = params.shift() as ReactNode;
    }
    Object.assign(options, params.shift());

    toasts.add({ title: options.heading, description: options.text, timeout: options.duration ?? 5000, type: options.variant });
}

const accents: Record<string, string> = {
    success: 'text-green-600 dark:text-green-400',
    warning: 'text-amber-500 dark:text-amber-400',
    danger: 'text-red-500 dark:text-red-400',
};

function ToastList() {
    const { toasts: shown } = Toast.useToastManager();

    return shown.map((item) => {
        const Mark = item.type === 'success' ? CheckCircleIcon : ExclamationTriangleIcon;

        return (
            <Toast.Root
                key={item.id}
                toast={item}
                data-ui-toast=""
                className={cn(
                    'absolute end-0 bottom-0 flex w-full gap-3 rounded-xl border border-zinc-200 bg-white p-3 ps-4 text-sm shadow-lg dark:border-zinc-600 dark:bg-zinc-700',
                    'transition-[opacity,translate] data-ending-style:opacity-0 data-starting-style:translate-y-2 data-starting-style:opacity-0',
                )}
            >
                {item.type && accents[item.type] && <Mark variant="mini" className={cn('mt-0.5', accents[item.type])} />}
                <div className="flex min-w-0 flex-1 flex-col gap-1 py-0.5">
                    <Toast.Title className="font-medium text-zinc-800 empty:hidden dark:text-white" />
                    <Toast.Description className="text-zinc-600 empty:hidden dark:text-zinc-300" />
                </div>
                <Toast.Close aria-label="Close" className="inline-flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-md text-zinc-400 hover:bg-zinc-800/5 hover:text-zinc-800 dark:hover:bg-white/15 dark:hover:text-white">
                    <XMarkIcon variant="micro" />
                </Toast.Close>
            </Toast.Root>
        );
    });
}

/** Where toasts appear: the bottom corner, above everything else. */
export function Toaster() {
    return (
        <Toast.Portal>
            <Toast.Viewport className="fixed end-4 bottom-4 z-[60] w-[calc(100%-2rem)] max-w-sm">
                <ToastList />
            </Toast.Viewport>
        </Toast.Portal>
    );
}

export const ToastProvider = Toast.Provider;
