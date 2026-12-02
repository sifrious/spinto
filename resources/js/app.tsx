import '../css/app.css';

import { FluxProvider } from '@fluxui-dev/react/inertia';
import { createInertiaApp } from '@inertiajs/react';
import type { ComponentType } from 'react';

const pages = import.meta.glob<{ default: ComponentType }>('./pages/**/*.tsx', { eager: true });

void createInertiaApp({
    resolve: (name) => {
        const page = pages[`./pages/${name}.tsx`];

        if (!page) {
            throw new Error(`Spinto has no page named ${name}.`);
        }

        return page.default;
    },
    withApp: (app) => <FluxProvider>{app}</FluxProvider>,
    progress: { color: '#0ea5e9', showSpinner: false },
});
