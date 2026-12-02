import { useLayoutEffect, type ReactNode } from 'react';

/**
 * The frame of a printable report, in place of the dashboard's shell: no navigation, and always the light theme,
 * whatever the viewer chose, because the page is made to be printed (SPEC R83). The theme comes back on the way out.
 *
 * A function declaration, so Inertia takes it as the page's layout component.
 */
export function ReportLayout({ children }: { children?: ReactNode }) {
    useLayoutEffect(() => {
        const root = document.documentElement;
        const wasDark = root.classList.contains('dark');
        const scheme = root.style.colorScheme;
        const light = () => {
            if (root.classList.contains('dark')) root.classList.remove('dark');
        };

        light();
        root.style.colorScheme = 'light';
        // The appearance setting re-applies `dark` when the system theme changes; the report stays light.
        const observer = new MutationObserver(light);
        observer.observe(root, { attributes: true, attributeFilter: ['class'] });

        return () => {
            observer.disconnect();
            root.style.colorScheme = scheme;
            if (wasDark) root.classList.add('dark');
        };
    }, []);

    return (
        <div className="min-h-dvh bg-zinc-100 text-zinc-900 print:min-h-0 print:bg-white" data-report-layout>
            {children}
        </div>
    );
}
