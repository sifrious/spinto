import '../css/app.css';

import { FluxProvider } from '@fluxui-dev/react/inertia';
import { createInertiaApp } from '@inertiajs/react';
import type { ComponentType } from 'react';
import AppShell from './layouts/AppShell';

// Tests sit beside their pages; they never ship.
const pages = import.meta.glob<{ default: ComponentType }>(['./pages/**/*.tsx', '!./pages/**/*.test.tsx'], { eager: true });

void createInertiaApp({
    resolve: (name) => {
        const page = pages[`./pages/${name}.tsx`];

        if (!page) {
            throw new Error(`Spinto has no page named ${name}.`);
        }

        return page.default;
    },
    // Every page renders inside the shell, which Inertia keeps mounted between visits.
    layout: () => AppShell,
    title: (title) => title || 'Spinto',
    withApp: (app) => <FluxProvider>{app}</FluxProvider>,
    progress: { color: '#4f46e5', showSpinner: false, delay: 250 },
    // The progress bar's <style> needs the document's CSP nonce, which the root view's scripts carry.
    nonce: document.querySelector<HTMLScriptElement>('script[nonce]')?.nonce,
});
