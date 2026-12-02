import { CSPProvider } from '@base-ui/react/csp-provider';
import { Link } from '@inertiajs/react';
import type { ComponentType, ReactNode } from 'react';
import { useAppearance } from './appearance';
import { type AnchorProps, RouterLink } from './link';
import { Toaster, ToastProvider, toasts } from './toast';

/** The page's Content Security Policy nonce, which the root view's scripts carry. */
function documentNonce(): string | undefined {
    if (typeof document === 'undefined') return undefined;

    return document.querySelector<HTMLScriptElement>('script[nonce]')?.nonce || undefined;
}

/** Keeps the saved appearance applied, also when the operating system's changes. */
function AppearanceSync() {
    useAppearance();

    return null;
}

/** Wraps the app once: Inertia's Link for in-app links, the CSP nonce for Base UI's inline styles, the appearance, and the toaster. */
export function UiProvider({ children }: { children: ReactNode }) {
    return (
        <RouterLink.Provider value={Link as unknown as ComponentType<AnchorProps>}>
            <CSPProvider nonce={documentNonce()}>
                <ToastProvider toastManager={toasts}>
                    <AppearanceSync />
                    {children}
                    <Toaster />
                </ToastProvider>
            </CSPProvider>
        </RouterLink.Provider>
    );
}
