import { Tooltip } from '@fluxui-dev/react';
import type { ReactNode } from 'react';
import type { Activity, Column, EntryRef, ErrorRecord, Known } from '../../contracts/spinto';
import { Duration, Identifier, isKnown, KnownValue, knownValue, Mono, StatusBadge, Time } from '../ui';
import { kindLabel } from '../workflows/status';

/** The value at a dot path of a row, such as `currentEntry` or `provenance.table`. */
export function valueAt(row: object, path: string): unknown {
    return path.split('.').reduce<unknown>((value, key) => (value !== null && typeof value === 'object' ? (value as Record<string, unknown>)[key] : undefined), row);
}

const number = new Intl.NumberFormat('en');

/** One table cell, drawn by its column's kind. */
export function Cell({ column, row, href }: { column: Column; row: object; href?: string | undefined }): ReactNode {
    const value = valueAt(row, column.key);

    switch (column.kind) {
        case 'identifier':
            return typeof value === 'string' ? <Identifier value={value} href={href} label={column.label} /> : <Fallback value={value} />;

        case 'status': {
            const activity = column.key === 'status' ? (valueAt(row, 'activity') as Activity | undefined) : undefined;
            const raw = valueAt(row, `${column.key}Raw`);

            return (
                <Known
                    value={value}
                    render={(status) =>
                        typeof status === 'string' ? <StatusBadge status={status} activity={activity} raw={typeof raw === 'string' ? raw : undefined} /> : <Fallback value={status} />
                    }
                />
            );
        }

        case 'timestamp':
            return <Known value={value} render={(at) => (typeof at === 'string' ? <Time value={at} /> : <Fallback value={at} />)} />;

        case 'duration': {
            const final = valueAt(row, 'durationIsFinal');

            return <Known value={value} render={(ms) => (typeof ms === 'number' ? <Duration ms={ms} final={final !== false} /> : <Fallback value={ms} />)} />;
        }

        case 'entry':
            return <Known value={value} render={(entry) => <EntryName entry={entry as EntryRef} />} />;

        case 'count':
            return <Known value={value} render={(count) => <span className="tabular-nums">{typeof count === 'number' ? number.format(count) : String(count)}</span>} />;

        case 'error':
            return <Known value={value} render={(error) => <ErrorLine error={error as ErrorRecord} />} />;

        case 'text':
        default:
            return <Known value={value} render={(text) => <Fallback value={text} />} />;
    }
}

function Known({ value, render }: { value: unknown; render: (value: unknown) => ReactNode }) {
    if (isKnown(value)) return <KnownValue value={value as Known<unknown>}>{render}</KnownValue>;
    if (value === null || value === undefined) return <KnownValue value={{ state: 'none' }} />;

    return <>{render(value)}</>;
}

function Fallback({ value }: { value: unknown }) {
    if (value === null || value === undefined) return <KnownValue value={{ state: 'none' }} />;
    if (Array.isArray(value)) return <>{value.join(', ')}</>;
    if (typeof value === 'object') return <Mono>{JSON.stringify(value)}</Mono>;

    return <>{String(value)}</>;
}

/** A journal entry: its kind, then its name as the runtime stores it. */
export function EntryName({ entry }: { entry: EntryRef }) {
    return (
        <span className="inline-flex max-w-full min-w-0 items-baseline gap-1.5">
            <span className="shrink-0 text-xs text-zinc-500 dark:text-zinc-400">{kindLabel(entry.kind)}</span>
            <Mono className="truncate text-zinc-800 dark:text-zinc-100">{entry.name}</Mono>
        </span>
    );
}

/** The first line of an error, in the danger tone, with the whole message on hover. */
export function ErrorLine({ error }: { error: ErrorRecord }) {
    const message = error.message.length > 600 ? `${error.message.slice(0, 600)}…` : error.message;

    return (
        <Tooltip content={<span className="block max-w-96 font-mono font-normal whitespace-pre-wrap">{message}</span>}>
            <span className="block max-w-[28rem] truncate text-tone-danger" data-error="">
                {error.firstLine}
            </span>
        </Tooltip>
    );
}

/**
 * The value of a `stacked` column, as a muted second line in another cell of its row: "started 4 minutes ago" under
 * the run, "last 2 minutes ago" under the duration, "try 3" under the entry. A first try, and a last activity that is
 * the run's own finish, add nothing to what the row shows, so they show nothing.
 */
export function FoldedValue({ column, word, row }: { column: Column; word: string; row: object }) {
    const raw = valueAt(row, column.key);
    const value = isKnown(raw) ? knownValue(raw) : raw;
    const finishedAt = valueAt(row, 'finishedAt');
    const shown =
        typeof value === 'number' ? value > 1 && number.format(value)
        : typeof value === 'string' && !(isKnown(finishedAt) && knownValue(finishedAt) === value) && <Time value={value} />;

    return shown ? (
        <span className="block text-xs text-zinc-500 dark:text-zinc-400" data-folded={column.key}>
            {word} {shown}
        </span>
    ) : null;
}
