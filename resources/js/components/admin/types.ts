/*
 * The props of Spinto's list pages, as src/dashboard/handlers/ renders them. Rows are spinto.v1 contracts; these
 * types only wrap them.
 */
import type { Paginated, RunFilters, RunSummary, Table } from '../../contracts/spinto';

/**
 * Why the store couldn't be read, in Spinto's own words. The store's or driver's error text stays in the
 * application's log, so the page never shows it.
 */
export interface ReadError {
    kind: 'listingUnsupported' | 'storeMissing' | 'schema' | 'invalidFilter' | 'storeError';
    title: string;
    hint: string;
    /** The columns a `schema` problem found missing. */
    missing: string[];
}

/** A read from the store: its result, or why it failed. A failed read renders a callout, never an error page. */
export type Outcome<T> = { state: 'ok'; value: T } | { state: 'error'; error: ReadError };

/** Props every list page receives. */
export interface ListPageProps<Row = RunSummary, Filters = RunFilters> {
    table: Table;
    filters: Filters;
    /** How often the page re-reads the store, from `SPINTO_POLL_SECONDS`. `0` turns polling off. */
    pollSeconds: number;
    rows: Outcome<Paginated<Row>>;
}
