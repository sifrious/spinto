import type { ComponentPropsWithRef } from 'react';
import { cn } from './utils';

type Align = 'start' | 'center' | 'end';

export type TableProps = ComponentPropsWithRef<'table'> & {
    /** Runs the first and last columns to the edge of a parent that sets `--ui-bleed`, such as a padded card. */
    bleed?: boolean;
    /** Classes for the box around the table and its scroll area, such as a `max-h-80`. */
    containerClassName?: string;
};

const bleedClasses =
    '[&_[data-ui-column]:first-child]:ps-[var(--ui-bleed,1.5rem)] [&_[data-ui-cell]:first-child]:ps-[var(--ui-bleed,1.5rem)] ' +
    '[&_[data-ui-column]:last-child]:pe-[var(--ui-bleed,1.5rem)] [&_[data-ui-cell]:last-child]:pe-[var(--ui-bleed,1.5rem)]';

/** A data table in a horizontal scroll area, with dividers between rows. */
export function Table({ bleed = false, containerClassName, className, ...props }: TableProps) {
    return (
        <div className={cn('flex flex-col', bleed && '-mx-[var(--ui-bleed,1.5rem)]', containerClassName)} data-ui-table-bleed={bleed ? '' : undefined}>
            <div className="overflow-auto">
                <table
                    {...props}
                    data-ui-table=""
                    className={cn('isolate min-w-full table-fixed border-separate border-spacing-0 whitespace-nowrap text-zinc-800 [&_dialog]:whitespace-normal', bleed && bleedClasses, className)}
                />
            </div>
        </div>
    );
}

function TableColumns({ sticky = false, className, children, ...props }: ComponentPropsWithRef<'thead'> & { sticky?: boolean }) {
    return (
        <thead {...props} data-ui-columns="" className={cn(sticky && 'sticky top-0 z-20', className) || undefined}>
            <tr>{children}</tr>
        </thead>
    );
}

const justify: Record<Align, string> = { start: '', center: 'justify-center', end: 'justify-end' };

function TableColumn({ align = 'start', className, children, ...props }: Omit<ComponentPropsWithRef<'th'>, 'align'> & { align?: Align }) {
    return (
        <th
            {...props}
            data-ui-column=""
            className={cn(
                'border-b border-zinc-800/10 px-3 py-3 text-start text-sm font-medium text-zinc-800 first:ps-0 last:pe-0 dark:border-white/20 dark:text-white',
                className,
            )}
        >
            <div className={cn('flex', justify[align])}>{children}</div>
        </th>
    );
}

function TableRows(props: ComponentPropsWithRef<'tbody'>) {
    return <tbody {...props} data-ui-rows="" />;
}

function TableRow(props: ComponentPropsWithRef<'tr'>) {
    return <tr {...props} data-ui-row="" />;
}

const cellAlign: Record<Align, string> = { start: '', center: 'text-center [&>*]:mx-auto', end: 'text-end [&>*]:ms-auto' };

function TableCell({ align = 'start', className, ...props }: Omit<ComponentPropsWithRef<'td'>, 'align'> & { align?: Align }) {
    return (
        <td
            {...props}
            data-ui-cell=""
            className={cn(
                'px-3 py-3 text-sm text-zinc-500 first:ps-0 last:pe-0 dark:text-zinc-300',
                'border-zinc-800/10 not-in-[tr:first-child]:border-t dark:border-white/20',
                cellAlign[align],
                className,
            )}
        />
    );
}

Table.Columns = TableColumns;
Table.Column = TableColumn;
Table.Rows = TableRows;
Table.Row = TableRow;
Table.Cell = TableCell;
