import { Table } from '@fluxui-dev/react';
import { Link, router } from '@inertiajs/react';
import { useMemo, useRef, type MouseEvent, type ReactNode } from 'react';
import type { Column, Table as TableSchema } from '../../contracts/spinto';
import { cn } from '../ui';
import { Cell, FoldedValue, valueAt } from './cells';

export type ResourceTableProps<Row extends object> = {
    table: TableSchema;
    rows: Row[];
    /** Names the table for screen readers, such as "Runs, newest first". */
    caption: string;
    /** Cells a page draws itself, by column key, for values no column kind covers. */
    cells?: Partial<Record<string, (row: Row) => ReactNode>>;
    /** Keeps the header in view while the rows scroll, inside a box no taller than the viewport. */
    sticky?: boolean;
    className?: string;
};

// Static, so Tailwind sees every class. A `stacked` column is never a column of the table: its value is a second
// line in another cell, and a card still gives it a line.
const hiddenBelow: Record<string, string> = {
    sm: 'max-sm:hidden',
    md: 'max-md:hidden',
    lg: 'max-lg:hidden',
    stacked: 'hidden',
};

/**
 * Where a `stacked` column's value goes: a second line in the cell of another column, `primary` being the record's
 * own, after a word that says what it is. A `stacked` column needs a place here, or the table leaves it out.
 */
const folds: Record<string, { into: string; word: string }> = {
    createdAt: { into: 'primary', word: 'started' },
    lastActivityAt: { into: 'durationMs', word: 'last' },
    tries: { into: 'currentEntry', word: 'try' },
};

const interactive = 'a, button, input, select, textarea, summary, label, [role="button"], [data-flux-tooltip-content]';

/** The URL of a row's record: the table's `recordUrl` with the row's `recordKey` in place of `{key}`. */
export function recordHref(table: TableSchema, row: object): string | undefined {
    const key = valueAt(row, table.recordKey);

    return key === undefined || key === null || table.recordUrl === '' ? undefined : table.recordUrl.replace('{key}', encodeURIComponent(String(key)));
}

/**
 * Any admin `Table` and its rows, drawn with Flux's Table: dense rows, a sticky header, columns that hide below their
 * `hiddenBelow` breakpoint, and, below 640px, one stacked card per row. Each row links to its record: its record-key
 * cell (or its first cell) is a real link for keyboards and screen readers, and a click anywhere else on the row
 * follows it too. A row whose status, entry or error changed since the last reload flashes once.
 */
export function ResourceTable<Row extends object>({ table, rows, caption, cells, sticky = true, className }: ResourceTableProps<Row>) {
    const keys = rowKeys(table, rows);
    const changed = useChangedRows(table, rows, keys);
    const primary = table.columns.find((column) => column.key === table.recordKey) ?? table.columns[0];
    const hostOf = (key: string) => (folds[key]?.into === 'primary' ? primary?.key : folds[key]?.into);
    const foldedInto = (host: Column) => table.columns.filter((column) => column.hiddenBelow === 'stacked' && hostOf(column.key) === host.key);

    const render = (column: Column, row: Row, href: string | undefined) => {
        const custom = cells?.[column.key];
        const linked = column === primary ? href : undefined;
        const content = custom ? custom(row) : <Cell column={column} row={row} href={column.kind === 'identifier' ? linked : undefined} />;

        if (linked && column.kind !== 'identifier') {
            return (
                <Link href={linked} className="rounded-sm font-medium text-zinc-900 underline-offset-4 hover:underline dark:text-white">
                    {content}
                </Link>
            );
        }

        return content;
    };

    const follow = (event: MouseEvent<HTMLElement>, href: string | undefined) => {
        if (!href || event.defaultPrevented || event.button !== 0) return;
        if (event.target instanceof Element && event.target.closest(interactive)) return;
        if (window.getSelection()?.toString()) return;

        if (event.metaKey || event.ctrlKey) {
            window.open(href, '_blank', 'noopener');
            return;
        }

        router.visit(href);
    };

    return (
        // Positioned, so screen-reader-only text in a cell scrolled out of view stays inside the table's scroll area
        // instead of widening the page.
        <div className={cn('relative min-w-0', className)} data-resource={table.resource}>
            <Table
                className="relative max-sm:hidden"
                containerClassName={cn('max-sm:hidden', sticky && 'sm:max-h-[max(24rem,calc(100dvh-17rem))]')}
                bleed
            >
                <caption className="sr-only">{caption}</caption>
                <Table.Columns sticky={sticky} className={cn(sticky && 'bg-white dark:bg-zinc-900')}>
                    {table.columns.map((column) => (
                        <Table.Column
                            key={column.key}
                            scope="col"
                            align={column.kind === 'count' ? 'end' : 'start'}
                            className={cn('py-2.5 text-xs font-medium tracking-wide text-zinc-500 dark:text-zinc-400', column.hiddenBelow && hiddenBelow[column.hiddenBelow])}
                        >
                            {column.label}
                        </Table.Column>
                    ))}
                </Table.Columns>
                <Table.Rows>
                    {rows.map((row, index) => {
                        const href = recordHref(table, row);
                        const key = keys[index]!;

                        return (
                            <Table.Row
                                key={key}
                                onClick={(event) => follow(event, href)}
                                className={cn(href && 'cursor-pointer hover:bg-zinc-50 dark:hover:bg-white/[3%]', changed.has(key) && 'animate-spinto-changed')}
                                data-changed={changed.has(key) ? '' : undefined}
                            >
                                {table.columns.map((column) => (
                                    <Table.Cell
                                        key={column.key}
                                        align={column.kind === 'count' ? 'end' : 'start'}
                                        className={cn(
                                            'py-2',
                                            column === primary && 'text-zinc-900 dark:text-white',
                                            // An error takes the room the other columns leave, and its first line is cut to fit. A
                                            // report prints it whole, in a column sized like the others.
                                            column.kind === 'error' && 'w-full max-w-0 min-w-32 in-data-report:w-auto in-data-report:max-w-[28rem] in-data-report:min-w-0',
                                            column.hiddenBelow && hiddenBelow[column.hiddenBelow],
                                        )}
                                    >
                                        {render(column, row, href)}
                                        {foldedInto(column).map((folded) => (
                                            <FoldedValue key={folded.key} column={folded} word={folds[folded.key]!.word} row={row} />
                                        ))}
                                    </Table.Cell>
                                ))}
                            </Table.Row>
                        );
                    })}
                </Table.Rows>
            </Table>

            <ul className="divide-y divide-zinc-800/10 sm:hidden dark:divide-white/15" aria-label={caption}>
                {rows.map((row, index) => {
                    const href = recordHref(table, row);
                    const key = keys[index]!;
                    const status = table.columns.find((column) => column.kind === 'status');
                    // A card leaves out what the table hides below lg, except an error the row has.
                    const details = table.columns.filter(
                        (column) => column !== primary && column !== status && (column.hiddenBelow !== 'lg' || (column.kind === 'error' && hasValue(valueAt(row, column.key)))),
                    );

                    return (
                        <li
                            key={key}
                            onClick={(event) => follow(event, href)}
                            className={cn('py-3', href && 'cursor-pointer', changed.has(key) && 'animate-spinto-changed')}
                            data-changed={changed.has(key) ? '' : undefined}
                        >
                            <div className="flex items-start justify-between gap-3">
                                <div className="min-w-0 text-sm text-zinc-900 dark:text-white">{primary && render(primary, row, href)}</div>
                                {status && <div className="shrink-0">{render(status, row, href)}</div>}
                            </div>
                            {details.length > 0 && (
                                <dl className="mt-2 grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-1 text-sm">
                                    {details.map((column) => (
                                        <div key={column.key} className="contents">
                                            <dt className="text-zinc-500 dark:text-zinc-400">{column.label}</dt>
                                            <dd className="min-w-0 truncate text-zinc-700 dark:text-zinc-200">{render(column, row, undefined)}</dd>
                                        </div>
                                    ))}
                                </dl>
                            )}
                        </li>
                    );
                })}
            </ul>
        </div>
    );
}

/**
 * Each row's key: its record key, or its position when it has none. A record listed more than once, such as a job with
 * two attempts, gets `#1`, `#2` after the first, so every row keeps a key of its own.
 */
export function rowKeys(table: TableSchema, rows: object[]): string[] {
    const seen = new Map<string, number>();

    return rows.map((row, index) => {
        const key = String(valueAt(row, table.recordKey) ?? index);
        const count = seen.get(key) ?? 0;

        seen.set(key, count + 1);

        return count === 0 ? key : `${key}#${count}`;
    });
}

function hasValue(value: unknown): boolean {
    return value !== null && typeof value === 'object' && (value as { state?: unknown }).state === 'value';
}

// The kinds whose change means something happened to the record. Times and durations change on every reload.
const meaningful = new Set(['status', 'entry', 'count', 'error', 'text']);

/**
 * The keys of rows whose meaningful cells differ from the rows the server sent before. Rows new to the table don't
 * count. Worked out once per set of rows, so re-rendering for any other reason doesn't cut the flash short.
 */
function useChangedRows(table: TableSchema, rows: object[], keys: string[]): Set<string> {
    const previous = useRef<Map<string, string> | null>(null);

    return useMemo(() => {
        const columns = table.columns.filter((column) => meaningful.has(column.kind));
        const current = new Map(rows.map((row, index) => [keys[index]!, JSON.stringify(columns.map((column) => valueAt(row, column.key)))]));
        const changed = new Set<string>();

        if (previous.current) {
            for (const [key, signature] of current) {
                const before = previous.current.get(key);

                if (before !== undefined && before !== signature) changed.add(key);
            }
        }

        previous.current = current;

        return changed;
    }, [rows]);
}
