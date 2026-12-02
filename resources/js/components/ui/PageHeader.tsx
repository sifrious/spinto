import { Head } from '@inertiajs/react';
import { Heading, Text } from '@fluxui-dev/react';
import type { ReactNode } from 'react';

export type PageHeaderProps = {
    title: string;
    description?: ReactNode;
    /** Controls at the end of the header, such as the connection status or a range selector. */
    actions?: ReactNode;
};

/** A page's title, what the page shows, and its controls. Sets the document title too. */
export function PageHeader({ title, description, actions }: PageHeaderProps) {
    return (
        <header className="mb-6 flex flex-wrap items-end justify-between gap-x-6 gap-y-3">
            <Head title={`${title} · Spinto`} />
            <div className="min-w-0">
                <Heading level={1} size="xl" className="tracking-tight">
                    {title}
                </Heading>
                {description && <Text className="mt-1 max-w-2xl">{description}</Text>}
            </div>
            {actions && <div className="flex flex-wrap items-center gap-3">{actions}</div>}
        </header>
    );
}
