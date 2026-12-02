import { Button } from '@fluxui-dev/react';
import { ChevronDoubleLeftIcon, ChevronLeftIcon, ChevronRightIcon } from '@fluxui-dev/react/icons';
import { usePage } from '@inertiajs/react';
import type { Paginated } from '@/contracts/spinto';
import { cn } from '@/components/ui';
import { currentUrl, withQuery } from './query';

/**
 * Where a cursor-paginated list stands, read from the URL. `cursor` is the last ID of the page before. `trail` lists,
 * comma-separated and oldest last, the cursors of the newer pages after the first, whose cursor is none. Both live in
 * the URL, so "Newer" works after a reload and from a shared link, not only through the browser's history:
 *
 *     page 1   (no cursor)
 *     page 2   ?cursor=A
 *     page 3   ?cursor=B&trail=A
 *     page 4   ?cursor=C&trail=A,B
 */
export function readTrail(pageUrl: string): { cursor: string | null; trail: string[] } {
    const params = currentUrl(pageUrl).searchParams;
    const cursor = params.get('cursor') || null;
    const trail = (params.get('trail') ?? '').split(',').filter(Boolean);

    return { cursor, trail: cursor === null ? [] : trail };
}

export type CursorPaginationProps = {
    page: Paginated<unknown>;
    /** What the list holds, such as "runs". */
    noun: string;
    className?: string;
};

const number = new Intl.NumberFormat('en');

/** "Newer" and "Older" for a list paged by cursor, newest first, with how much is shown. */
export function CursorPagination({ page, noun, className }: CursorPaginationProps) {
    const { url } = usePage();
    const { cursor, trail } = readTrail(url);
    const pageNumber = cursor === null ? 1 : trail.length + 2;

    const newer = cursor === null ? null : withQuery(url, { cursor: trail.at(-1) ?? null, trail: trail.slice(0, -1).join(',') || null });
    const older = page.nextCursor === null ? null : withQuery(url, { cursor: page.nextCursor, trail: (cursor === null ? [] : [...trail, cursor]).join(',') || null });
    const newest = pageNumber > 2 ? withQuery(url, { cursor: null, trail: null }) : null;

    const count = page.items.length;
    const total = page.total.state === 'value' ? page.total.value : null;

    if (newer === null && older === null && count === 0) return null;

    return (
        <nav aria-label={`${noun} pages`} className={cn('flex flex-wrap items-center justify-between gap-3 pt-3', className)}>
            <p className="text-xs font-medium text-zinc-500 tabular-nums dark:text-zinc-400" aria-live="polite">
                {count === 0 ? `No ${noun} on this page` : `${number.format(count)} ${noun}`}
                {total !== null && ` of ${number.format(total)}`}
                {pageNumber > 1 && ` · page ${pageNumber}`}
            </p>
            <div className="flex items-center gap-2">
                {newest && (
                    <Button size="sm" variant="ghost" icon={ChevronDoubleLeftIcon} href={newest}>
                        Newest
                    </Button>
                )}
                {newer ? (
                    <Button size="sm" variant="outline" icon={ChevronLeftIcon} href={newer} rel="prev">
                        Newer
                    </Button>
                ) : (
                    <Button size="sm" variant="outline" icon={ChevronLeftIcon} disabled>
                        Newer
                    </Button>
                )}
                {older ? (
                    <Button size="sm" variant="outline" iconTrailing={ChevronRightIcon} href={older} rel="next">
                        Older
                    </Button>
                ) : (
                    <Button size="sm" variant="outline" iconTrailing={ChevronRightIcon} disabled>
                        Older
                    </Button>
                )}
            </div>
        </nav>
    );
}
