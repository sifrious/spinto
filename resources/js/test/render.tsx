import { FluxProvider } from '@fluxui-dev/react/inertia';
import type { Page } from '@inertiajs/core';
import { App } from '@inertiajs/react';
import { render } from '@testing-library/react';
import type { ComponentType } from 'react';
import AppShell from '../layouts/AppShell';
import { panel } from './fixtures';

/** Renders a page inside the app shell, as Inertia would on a first visit to `url`, with the shared `spinto` prop. */
export function renderPage<Props extends object>(component: string, Page: ComponentType<Props>, props: Props, url: string) {
    const page = {
        component,
        props: { errors: {}, spinto: panel, ...props },
        url,
        version: null,
        rescuedProps: [],
        flash: {},
    } as unknown as Page;

    window.history.replaceState(null, '', url);

    return render(
        <FluxProvider>
            <App initialPage={page} initialComponent={Page as ComponentType} resolveComponent={() => Page as ComponentType} defaultLayout={() => AppShell} />
        </FluxProvider>,
    );
}
