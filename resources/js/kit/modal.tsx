import { Dialog } from '@base-ui/react/dialog';
import type { ReactElement, ReactNode } from 'react';
import { XMarkIcon } from './icons';
import { cn } from './utils';

export type ModalProps = {
    open?: boolean;
    onOpenChange?: (open: boolean) => void;
    /** The element that opens the modal, such as a Button. */
    trigger?: ReactElement;
    /** Slides a panel in from an edge instead of centring a dialog. */
    flyout?: boolean;
    position?: 'bottom' | 'right';
    className?: string;
    'aria-label'?: string;
    'aria-labelledby'?: string;
    children?: ReactNode;
};

const centred =
    'fixed top-1/2 left-1/2 w-[calc(100%-2rem)] max-w-xl -translate-x-1/2 -translate-y-1/2 rounded-xl p-6 shadow-lg sm:p-8 ' +
    'max-h-[calc(100dvh-2rem)] overflow-y-auto transition-[opacity,scale] data-ending-style:scale-95 data-ending-style:opacity-0 data-starting-style:scale-95 data-starting-style:opacity-0';

const flyouts = {
    bottom: 'fixed inset-x-0 bottom-0 max-h-dvh overflow-y-auto border-t p-8 transition-transform data-ending-style:translate-y-12 data-starting-style:translate-y-12',
    right: 'fixed inset-y-0 end-0 w-full overflow-y-auto border-s p-8 transition-transform md:w-[25rem] data-ending-style:translate-x-12 data-starting-style:translate-x-12',
};

/** A dialog on Base UI's Dialog: focus moves in and is kept there, Escape and the close button close it. */
export function Modal({ open, onOpenChange, trigger, flyout = false, position = 'right', className, children, ...aria }: ModalProps) {
    return (
        <Dialog.Root open={open} onOpenChange={(next) => onOpenChange?.(next)}>
            {trigger && <Dialog.Trigger render={trigger as ReactElement<Record<string, unknown>>} />}
            <Dialog.Portal>
                <Dialog.Backdrop className="fixed inset-0 z-40 bg-black/10 transition-opacity data-ending-style:opacity-0 data-starting-style:opacity-0 dark:bg-black/40" />
                <Dialog.Popup
                    {...aria}
                    data-ui-modal=""
                    className={cn(
                        'z-50 border-zinc-200 bg-white text-zinc-800 ring-1 ring-black/5 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-200 dark:ring-white/10',
                        flyout ? flyouts[position] : centred,
                        className,
                    )}
                >
                    {children}
                    <Dialog.Close
                        aria-label="Close"
                        className="absolute end-0 top-0 mt-4 me-4 inline-flex size-8 cursor-pointer items-center justify-center rounded-md text-zinc-400 hover:bg-zinc-800/5 hover:text-zinc-800 dark:hover:bg-white/15 dark:hover:text-white"
                    >
                        <XMarkIcon variant="mini" />
                    </Dialog.Close>
                </Dialog.Popup>
            </Dialog.Portal>
        </Dialog.Root>
    );
}

/** Closes the modal it is in when its child, such as a Cancel button, is clicked. */
function ModalClose({ children }: { children: ReactElement }) {
    return <Dialog.Close render={children as ReactElement<Record<string, unknown>>} />;
}

Modal.Close = ModalClose;
