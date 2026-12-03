import { Button } from '../../kit';
import { ChevronDoubleLeftIcon, ChevronLeftIcon, ChevronRightIcon } from '../../kit/icons';
import { usePage } from '@inertiajs/react';
import type { Paginated } from '../../contracts/spinto';
import { cn } from '../ui';
import { currentUrl, newestPage, withQuery } from './query';

/** How many cursors a URL carries back. A server refuses a URL that is too long, and a cursor can have a hundred characters. */
const TRAIL = 20;

/**
 * Where a cursor-paginated list stands, read from the URL. `cursor` is the last ID of the page before. `trail` lists,
 * comma-separated and oldest last, the cursors of the newer pages after the first, whose cursor is none. Both live in
 * the URL, so "Newer" works after a reload and from a shared link, not only through the browser's history:
 *
 *     page 1    (no cursor)
 *     page 2    ?cursor=A
 *     page 3    ?cursor=B&trail=A
 *     page 4    ?cursor=C&trail=A,B
 *     page 23   ?cursor=V&trail=B,C,…,U&page=23
 *
 * Past `TRAIL` cursors the newest pages' are left out, and `page` keeps the number.
 */
export function readTrail(pageUrl: string): { cursor: string | null; trail: string[]; page: number } {
    const params = currentUrl(pageUrl).searchParams;
    const cursor = params.get('cursor') || null;
    if (cursor === null) return { cursor, trail: [], page: 1 };

    const trail = (params.get('trail') ?? '').split(',').filter(Boolean);

    return { cursor, trail, page: Math.max(trail.length + 2, Math.trunc(Number(params.get('page'))) || 0) };
}

/** The URL of the list's page number `page`, which starts after `cursor`. */
function at(url: string, cursor: string, trail: string[], page: number): string {
    const kept = trail.slice(-TRAIL);

    return withQuery(url, { cursor, trail: kept.join(',') || null, page: page > kept.length + 2 ? String(page) : null });
}

/** The URLs of the pages on either side. A page past the trail's end can't be gone back to, except to the newest. */
export function around(url: string, next: string | null): { newer: string | null; older: string | null } {
    const { cursor, trail, page } = readTrail(url);
    const before = trail.at(-1);

    return {
        newer: before !== undefined ? at(url, before, trail.slice(0, -1), page - 1) : page === 2 ? withQuery(url, newestPage) : null,
        older: next === null ? null : at(url, next, cursor === null ? [] : [...trail, cursor], page + 1),
    };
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
    const { page: pageNumber } = readTrail(url);
    const { newer, older } = around(url, page.nextCursor);
    const newest = pageNumber > 2 ? withQuery(url, newestPage) : null;

    const count = page.items.length;
    const total = page.total.state === 'value' ? page.total.value : null;

    if (pageNumber === 1 && older === null && count === 0) return null;

    return (
        <nav aria-label={`${noun} pages`} className={cn('flex flex-wrap items-center justify-between gap-3 pt-3', className)}>
            <p className="text-xs font-medium text-zinc-500 tabular-nums dark:text-zinc-400" aria-live="polite">
                {count === 0 ? `No ${noun} on this page` : `${number.format(count)} shown`}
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
