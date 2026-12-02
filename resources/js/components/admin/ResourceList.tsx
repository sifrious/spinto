import { Button } from '../../kit';
import { XMarkIcon } from '../../kit/icons';
import { usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';
import { ConnectionStatus, EmptyState, PageHeader } from '../ui';
import { BoundsNotice } from './BoundsNotice';
import { CursorPagination, readTrail } from './CursorPagination';
import { describeEmpty } from './emptyState';
import { applyFilters, withQuery } from './query';
import { ReadErrorCallout } from './ReadErrorCallout';
import { ResourceFilters } from './ResourceFilters';
import { ResourceTable } from './ResourceTable';
import type { ListPageProps } from './types';
import { useLiveReload } from './useLiveReload';

export type ResourceListProps<Row extends object> = {
    props: ListPageProps<Row, unknown>;
    title: string;
    description?: ReactNode;
    /** What the list holds, in the plural: "runs", "failed runs". */
    noun: string;
    /** Names the table for screen readers. */
    caption: string;
    searchPlaceholder?: string;
    cells?: Partial<Record<string, (row: Row) => ReactNode>>;
    /** Shown between the filters and the table, such as a note about what the list leaves out. */
    notice?: ReactNode;
    /** Controls in the header before the live status, such as the Export button. */
    actions?: ReactNode;
};

/**
 * A list page: header with live status, filters, the table (or why it's empty, or why the store couldn't be read),
 * and cursor pagination. The rows re-read the store every `pollSeconds` with a partial reload of `rows` only.
 */
export function ResourceList<Row extends object>({ props, title, description, noun, caption, searchPlaceholder, cells, notice, actions }: ResourceListProps<Row>) {
    const { url } = usePage();
    const live = useLiveReload(['rows'], props.pollSeconds);
    const { table, rows } = props;
    const paged = readTrail(url).cursor !== null;

    return (
        <>
            <PageHeader
                title={title}
                description={description}
                actions={
                    <>
                        {actions}
                        <ConnectionStatus state={live.state} updatedAt={live.updatedAt} intervalSeconds={live.intervalSeconds} reason={live.reason} />
                    </>
                }
            />

            <ResourceFilters filters={table.filters} label={`Filter ${noun}`} searchPlaceholder={searchPlaceholder} />

            {notice}

            {rows.state === 'error' ? (
                <ReadErrorCallout error={rows.error} />
            ) : (
                <div className="space-y-6">
                    <BoundsNotice bounds={rows.value.bounds} />
                    <section className="overflow-hidden rounded-xl border border-zinc-200 bg-white px-4 [--ui-bleed:1rem] dark:border-zinc-700 dark:bg-zinc-900" aria-label={caption}>
                        {rows.value.items.length > 0 ? (
                            <ResourceTable table={table} rows={rows.value.items} caption={caption} cells={cells} />
                        ) : (
                            <ListEmpty table={table} noun={noun} paged={paged} url={url} />
                        )}
                        <CursorPagination page={rows.value} noun={noun} className="border-t border-zinc-800/10 pb-3 dark:border-white/15" />
                    </section>
                </div>
            )}
        </>
    );
}

/** Why a list has no rows: nothing yet, nothing matches the filters, or the pages ran out, with the way back. */
export function ListEmpty({ table, noun, paged, url }: { table: ListPageProps['table']; noun: string; paged: boolean; url: string }) {
    const empty = describeEmpty(table, { noun, paged });

    const action = empty.exhausted ? (
        <Button size="sm" variant="outline" href={withQuery(url, { cursor: null, trail: null })}>
            Back to the newest
        </Button>
    ) : empty.filtered ? (
        <Button
            size="sm"
            variant="outline"
            icon={XMarkIcon}
            onClick={() => applyFilters(url, Object.fromEntries(table.filters.map((filter) => [filter.key, null])))}
        >
            Clear filters
        </Button>
    ) : undefined;

    return <EmptyState heading={empty.heading} body={empty.body} action={action} />;
}
