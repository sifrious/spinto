import type { Filter, Table } from '../../contracts/spinto';

const ranges: Record<string, string> = {
    '1h': 'in the last hour',
    '24h': 'in the last 24 hours',
    '7d': 'in the last 7 days',
    '30d': 'in the last 30 days',
};

export type EmptyDescription = {
    heading: string;
    body: string;
    /** Whether filters are narrowing the list, so clearing them could show something. */
    filtered: boolean;
    /** Whether the list is past its last page. */
    exhausted: boolean;
};

/**
 * What an empty list says, for the filters that emptied it: "No failed runs of customers.onboard matching “01a2” in
 * the last 24 hours". Without filters, the table's own empty state. Past the last page, that there's nothing older.
 */
const runFilters = new Set(['status', 'workflow', 'search', 'attribute', 'range']);

export function describeEmpty(table: Table, { noun, paged }: { noun: string; paged: boolean }): EmptyDescription {
    const value = (key: string) => table.filters.find((filter: Filter) => filter.key === key && filter.value)?.value ?? null;
    const label = (key: string) => {
        const filter = table.filters.find((candidate) => candidate.key === key);

        return filter?.options.find((option) => option.value === filter.value)?.label ?? filter?.value ?? null;
    };

    const status = value('status');
    const workflow = value('workflow');
    const search = value('search');
    const attribute = value('attribute');
    const range = value('range') === 'all' ? null : value('range');
    // Filters other lists add, such as a failed job's connection and queue.
    const others = table.filters.filter((filter) => !runFilters.has(filter.key) && filter.value).map((filter) => `with ${filter.label.toLowerCase()} “${filter.value}”`);
    const filtered = [status, workflow, search, attribute, range].some((part) => part !== null) || others.length > 0;

    if (paged) {
        return {
            heading: `No older ${noun}`,
            body: `You've reached the oldest of the ${noun}${filtered ? ' that match these filters' : ''}.`,
            filtered,
            exhausted: true,
        };
    }

    if (!filtered) {
        return { heading: table.emptyState.heading, body: table.emptyState.body, filtered, exhausted: false };
    }

    const parts = [
        `No ${status ? `${label('status')?.toLowerCase()} ` : ''}${noun}`,
        workflow && `of ${workflow}`,
        search && `matching “${search}”`,
        attribute && `with ${attribute}`,
        range && (ranges[range] ?? `in ${label('range')}`),
        ...others,
    ].filter(Boolean);

    return {
        heading: parts.join(' '),
        body: range
            ? 'Nothing in the store matches these filters. Try a wider time range, or clear the filters.'
            : others.length > 0
              ? 'Nothing matches these filters.'
              : 'Nothing in the store matches these filters.',
        filtered,
        exhausted: false,
    };
}
