/*
 * A development-only preview of Spinto's pages with fixture props, for design review and the browser checks in
 * tests/browser/. Vite's dev server serves it; the production build never includes it, and the crate never serves it.
 * Fixtures prove presentation only.
 *
 *     npx vite --port 5199
 *     open http://localhost:5199/vendor/spinto/resources/js/test/preview/index.html?page=Runs/Index
 */
import '../../../css/app.css';

import { FluxProvider } from '@fluxui-dev/react/inertia';
import type { Page } from '@inertiajs/core';
import { App } from '@inertiajs/react';
import type { ComponentType } from 'react';
import { createRoot } from 'react-dom/client';
import AppShell from '../../layouts/AppShell';
import { panel } from '../fixtures';
import { previews } from './pages';

const name = new URLSearchParams(window.location.search).get('page') ?? 'Overview';
const preview = previews[name];
const root = createRoot(document.getElementById('app')!);

if (!preview) {
    root.render(<p style={{ padding: 24 }}>No preview named {name}. Try one of: {Object.keys(previews).join(', ')}.</p>);
} else {
    const page = {
        component: preview.component,
        props: { errors: {}, spinto: panel, ...preview.props },
        url: preview.url,
        version: null,
        rescuedProps: [],
        flash: {},
    } as unknown as Page;

    root.render(
        <FluxProvider>
            <App initialPage={page} initialComponent={preview.page as ComponentType} resolveComponent={() => preview.page as ComponentType} defaultLayout={() => AppShell} />
        </FluxProvider>,
    );
}
