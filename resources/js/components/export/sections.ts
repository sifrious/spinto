import type { Filter, ReportKind, RunFilters } from '../../contracts/spinto';

/*
 * What a report can hold, as src/exports/mod.rs lists it, and the URL that asks the server for one. The server decides
 * what an export includes; this list only fills the export dialog, and a test keeps it in step with the Rust one.
 */

export interface SectionSpec {
    key: string;
    label: string;
    /** Whether an export includes it unless the dialog says otherwise. */
    default: boolean;
}

/** The section that holds payloads: off unless chosen, and never offered when `SPINTO_PAYLOADS=hidden`. */
export const PAYLOADS = 'payloads';

const list: SectionSpec[] = [
    { key: 'summary', label: 'Summary', default: true },
    { key: 'runs', label: 'Runs', default: true },
];

export const reportSections: Record<ReportKind, SectionSpec[]> = {
    run: [
        { key: 'graph', label: 'Execution graph', default: true },
        { key: 'timeline', label: 'Timeline', default: true },
        { key: 'entries', label: 'Journal', default: true },
        { key: 'attempts', label: 'Attempt tree', default: true },
        { key: 'waits', label: 'Waits', default: true },
        { key: 'checks', label: 'Checks', default: true },
        { key: PAYLOADS, label: 'Payloads', default: false },
    ],
    runs: list,
    failures: list,
    waiting: list,
    queues: [
        { key: 'queues', label: 'Queue depth', default: true },
        { key: 'failedJobs', label: 'Failed jobs', default: true },
        { key: 'batches', label: 'Batches', default: true },
        { key: PAYLOADS, label: 'Failed job payloads', default: false },
    ],
    environment: [{ key: 'capabilities', label: 'Capabilities', default: true }],
};

/** The sections an export includes unless the dialog says otherwise. */
export function defaultSections(kind: ReportKind): string[] {
    return reportSections[kind].filter((section) => section.default).map((section) => section.key);
}

/** Whether a report of this kind reads a list, so the dialog offers how many rows. */
export function hasRows(kind: ReportKind): boolean {
    return kind === 'runs' || kind === 'failures' || kind === 'waiting' || kind === 'queues';
}

/**
 * Every filter a list page applies: the table's own controls, and the attribute filter (`?attribute=customer=42`),
 * which the page applies without a control of its own. An export of the page then holds the rows the page holds.
 */
export function pageFilters(filters: Filter[], applied: RunFilters): Filter[] {
    if (!applied.attribute || filters.some((filter) => filter.key === 'attribute')) return filters;

    return [...filters, { key: 'attribute', label: 'Attribute', kind: 'search', options: [], value: applied.attribute }];
}

/** The row limits the dialog offers. The server reads at most 1,000. */
export const ROW_LIMITS = [25, 100, 500, 1000] as const;
export const DEFAULT_ROWS = 100;

export interface ExportRequest {
    kind: ReportKind;
    /** The run, for a run report. */
    runId?: string;
    format: 'pdf' | 'json';
    sections: string[];
    /** Filter values by query key. Blank values are left out. */
    filters?: Record<string, string | null>;
    rows?: number;
}

/** The URL of a report: the printable page for `pdf`, the download for `json`. */
export function exportUrl(base: string, { kind, runId, format, sections, filters = {}, rows }: ExportRequest): string {
    const path = kind === 'run' ? `${base}/reports/run/${encodeURIComponent(runId ?? '')}` : `${base}/reports/${kind}`;
    const query = new URLSearchParams();

    if (format === 'json') query.set('format', 'json');
    query.set('sections', sections.join(','));

    for (const [key, value] of Object.entries(filters)) {
        if (value !== null && value.trim() !== '') query.set(key, value.trim());
    }

    if (rows !== undefined && hasRows(kind)) query.set('rows', String(rows));

    return `${path}?${query.toString()}`;
}
