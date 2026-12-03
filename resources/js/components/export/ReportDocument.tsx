import { Button, Heading, Text } from '../../kit';
import { ArrowLeftIcon, CodeBracketIcon, PrinterIcon } from '../../kit/icons';
import { Head, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';
import type { Paginated, Report, Table } from '../../contracts/spinto';
import { BrandMark } from '../../layouts/AppShell';
import { BoundsNotice, ResourceTable, TableSection, valueAt } from '../admin';
import { KnownValue, formatDateTime, formatLocal, formatUtc, isKnown } from '../ui';
import { cn } from '../ui/cn';
import { sources } from '../workflows/inspector/EvidencePanel';
import { PayloadsOpen } from '../workflows/inspector/PayloadInspector';

const number = new Intl.NumberFormat('en');

/** Lists print on landscape Letter, so every column the dashboard shows at full width fits without cutting a word. */
const LANDSCAPE = new Set<Report['kind']>(['runs', 'failures', 'waiting', 'queues']);

/**
 * A printable report on a US Letter sheet (SPEC R83): a toolbar on screen with the way back, the JSON of the same
 * report, and Save as PDF; then the report's header, its sections, and where its records came from. On paper only
 * the sheet prints, with page numbers in the margin (resources/css/print.css).
 */
export function ReportDocument({ report, back, children }: { report: Report; back: { href: string; label: string }; children: ReactNode }) {
    const { url } = usePage();
    const json = withFormat(url, 'json');
    const wide = LANDSCAPE.has(report.kind);

    return (
        <>
            <Head title={`${report.title} report · Spinto`} />

            <header className="sticky top-0 z-10 border-b border-zinc-200 bg-white/90 backdrop-blur print:hidden" data-report-toolbar>
                <div className={cn('mx-auto flex flex-wrap items-center justify-between gap-3 px-4 py-3', wide ? 'max-w-[11in]' : 'max-w-[8.5in]')}>
                    <Button href={back.href} variant="ghost" size="sm" icon={ArrowLeftIcon}>
                        {back.label}
                    </Button>
                    <div className="flex flex-wrap items-center gap-2">
                        <Text size="sm" className="hidden sm:block">
                            Choose “Save as PDF” in the print dialog.
                        </Text>
                        <Button href={json} variant="ghost" size="sm" icon={CodeBracketIcon} download>
                            JSON
                        </Button>
                        <Button variant="primary" size="sm" icon={PrinterIcon} onClick={() => window.print()}>
                            Save as PDF
                        </Button>
                    </div>
                </div>
            </header>

            <main
                className={cn(
                    'mx-auto my-8 w-full bg-white px-[0.6in] py-[0.6in] shadow-sm ring-1 ring-zinc-200 print:m-0 print:max-w-none print:p-0 print:shadow-none print:ring-0',
                    wide ? 'max-w-[11in]' : 'max-w-[8.5in]',
                )}
                data-report={report.kind}
                data-report-page={wide ? 'landscape' : 'portrait'}
            >
                <ReportHeader report={report} />
                {/* Tighter on paper, so a list starts on the page with the summary above it. */}
                <div className="mt-10 space-y-10 print:mt-8 print:space-y-8">
                    <PayloadsOpen value>{children}</PayloadsOpen>
                </div>
            </main>
        </>
    );
}

/** The report's URL with `format` set, for the JSON of the same report. */
function withFormat(pageUrl: string, format: string): string {
    const url = new URL(pageUrl, typeof window === 'undefined' ? 'http://localhost' : window.location.origin);
    url.searchParams.set('format', format);

    return `${url.pathname}${url.search}`;
}

const kindWords: Record<Report['kind'], string> = {
    run: 'Run report',
    runs: 'Runs report',
    failures: 'Failures report',
    waiting: 'Waiting runs report',
    queues: 'Queues report',
    environment: 'Environment report',
};

/** Who and what the report is: the brand, the application, the title, when it was read, and what it holds and leaves out. */
export function ReportHeader({ report }: { report: Report }) {
    const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;

    return (
        <header className="space-y-6 border-b border-zinc-200 pb-8" data-report-header>
            <div className="flex items-center justify-between gap-4">
                <span className="flex items-center gap-2">
                    <BrandMark />
                    <span className="text-[0.9375rem] font-semibold tracking-tight text-zinc-900">Spinto</span>
                    <span className="text-sm text-zinc-500">· {kindWords[report.kind]}</span>
                </span>
                <span className="truncate text-sm font-medium text-zinc-700">{report.application}</span>
            </div>

            <div className="space-y-1">
                <Heading level={1} size="xl" className="!text-3xl tracking-tight break-words">
                    {report.title}
                </Heading>
                <p className="text-sm text-zinc-600">
                    Read <time dateTime={report.readAt}>{formatLocal(report.readAt)}</time>
                    <span className="text-zinc-500"> · {formatUtc(report.readAt).replace(/\.\d{3} UTC$/, ' UTC')}</span>
                </p>
            </div>

            <dl className="grid grid-cols-[8rem_minmax(0,1fr)] gap-x-6 gap-y-3 text-sm">
                <dt className="text-zinc-500">Filters</dt>
                <dd>
                    {report.filters.length > 0 ? (
                        <ul className="flex flex-wrap gap-x-4 gap-y-1">
                            {report.filters.map((filter) => (
                                <li key={filter.key}>
                                    <span className="text-zinc-500">{filter.label}:</span> <span className="font-medium text-zinc-900">{filter.text}</span>
                                </li>
                            ))}
                        </ul>
                    ) : (
                        <span className="text-zinc-600">None</span>
                    )}
                </dd>

                <dt className="text-zinc-500">Sections</dt>
                <dd className="text-zinc-900">{report.sections.length > 0 ? report.sections.map((section) => section.label).join(' · ') : 'None'}</dd>

                {report.omitted.length > 0 && (
                    <>
                        <dt className="text-zinc-500">Left out</dt>
                        <dd>
                            <ul className="space-y-1">
                                {report.omitted.map((section) => (
                                    <li key={section.key} data-omitted={section.key}>
                                        <span className="font-medium text-zinc-900">{section.label}</span>
                                        {section.reason && <span className="text-zinc-600">: {section.reason}</span>}
                                    </li>
                                ))}
                            </ul>
                        </dd>
                    </>
                )}

                <dt className="text-zinc-500">Payloads</dt>
                <dd className="text-zinc-700" data-redaction={report.payloads}>
                    {report.payloads === 'hidden' ? (
                        <>
                            <code className="font-mono text-xs">SPINTO_PAYLOADS=hidden</code>: the report holds no payloads.
                        </>
                    ) : (
                        <>
                            Redacted as on the dashboard: values under sensitive keys (<code className="font-mono text-xs">SPINTO_REDACT_KEYS</code>) read{' '}
                            <code className="font-mono text-xs">[redacted]</code>.
                        </>
                    )}{' '}
                    Context values are never included, and hidden context isn’t named.
                </dd>

                <dt className="text-zinc-500">Times</dt>
                <dd className="text-zinc-700">In {zone}, as this browser shows them. Spinto read the records one after another, from the time above on.</dd>

                <ReportSources report={report} />
            </dl>
        </header>
    );
}

/**
 * A section of a report: its heading, and its content. `lead` prints on the same page as the heading, so a chart is
 * never parted from its title by a page break; Chromium doesn't keep a heading with a picture that follows it.
 */
export function ReportSection({
    id,
    title,
    description,
    aside,
    lead,
    children,
}: {
    id: string;
    title: string;
    description?: ReactNode;
    aside?: ReactNode;
    lead?: ReactNode;
    children?: ReactNode;
}) {
    return (
        <section aria-labelledby={`report-${id}`} className="space-y-4" data-report-section={id}>
            <div className="space-y-4 break-inside-avoid">
                <div className="flex flex-wrap items-end justify-between gap-3 break-after-avoid">
                    <div className="min-w-0">
                        <Heading id={`report-${id}`} size="lg" level={2}>
                            {title}
                        </Heading>
                        {description && (
                            <Text size="sm" className="mt-0.5 text-zinc-500">
                                {description}
                            </Text>
                        )}
                    </div>
                    {aside}
                </div>
                {lead}
            </div>
            {children}
        </section>
    );
}

/**
 * Where the report's records came from, each source once, and that reading changed nothing. Among the facts at the top,
 * so it opens the report instead of closing it alone on a last page.
 */
function ReportSources({ report }: { report: Report }) {
    return (
        <>
            <dt className="text-zinc-500">Sources</dt>
            <dd className="space-y-1 text-zinc-700" data-report-sources>
                {report.provenance.length > 0 ? (
                    <ul className="space-y-1">
                        {report.provenance.map((source, index) => (
                            <li key={index}>
                                <span className="text-zinc-900">{sources[source.source]}</span>
                                <span>
                                    {' · '}
                                    {[source.store, source.connection && `connection ${source.connection}`, source.table && `table ${source.table}`].filter(Boolean).join(' · ')}
                                </span>
                            </li>
                        ))}
                    </ul>
                ) : (
                    <p>No records.</p>
                )}
                <p className="text-zinc-600">
                    Spinto only reads: making this report changed nothing in the store. Contract <code className="font-mono text-xs">{report.contractVersion}</code>.
                </p>
            </dd>
        </>
    );
}

/** A table schema for paper: every column shows, whatever the screen width would hide. */
export function printable(table: Table): Table {
    return {
        ...table,
        columns: table.columns.map((column) => ({ ...column, hiddenBelow: null })),
    };
}

/** Times as dates, not "3 minutes ago": a report is read later than it was made. */
export function absoluteTimes<Row extends object>(table: Table): Partial<Record<string, (row: Row) => ReactNode>> {
    return Object.fromEntries(
        table.columns
            .filter((column) => column.kind === 'timestamp')
            .map((column) => [
                column.key,
                (row: Row) => {
                    const value = valueAt(row, column.key);

                    if (typeof value === 'string') return <TableTime value={value} />;
                    if (isKnown(value)) return <KnownValue value={value}>{(at) => <TableTime value={at as string} />}</KnownValue>;

                    return <KnownValue value={{ state: 'none' }} />;
                },
            ]),
    );
}

/**
 * A time in a report's table: its date and its clock each kept on one line, so a narrow column breaks between them
 * rather than inside the date, and a row stays two lines tall.
 */
function TableTime({ value }: { value: string }) {
    const at = Date.parse(value);

    if (Number.isNaN(at)) return value;

    const text = formatDateTime(at);
    const clock = text.lastIndexOf(' ');

    return (
        <time dateTime={new Date(at).toISOString()} className="tabular-nums">
            <span className="whitespace-nowrap">{text.slice(0, clock)}</span> <span className="whitespace-nowrap">{text.slice(clock + 1)}</span>
        </time>
    );
}

/** A list in a report: the page's table schema and cells, every column shown and times as dates, or why it is empty. */
export function ReportTable<Row extends object>({
    table,
    rows,
    caption,
    cells,
    empty,
}: {
    table: Table;
    rows: Row[];
    caption: string;
    cells?: Partial<Record<string, (row: Row) => ReactNode>>;
    empty?: string;
}) {
    const schema = printable(table);

    return (
        <TableSection label={caption} className="print:overflow-visible">
            {rows.length > 0 ? (
                <ResourceTable table={schema} rows={rows} caption={caption} cells={{ ...absoluteTimes<Row>(schema), ...cells }} sticky={false} />
            ) : (
                <p className="py-6 text-sm text-zinc-600">{empty ?? table.emptyState.heading}</p>
            )}
        </TableSection>
    );
}

/** That the list holds only the newest rows the export asked for, when more match, and what a limit cut. */
export function MoreRows({ page, noun }: { page: Paginated<unknown>; noun: string }) {
    return (
        <>
            {page.nextCursor !== null && (
                <Text size="sm" className="text-zinc-600" data-more-rows>
                    More {noun} match these filters: the report holds the newest {number.format(page.items.length)}. Export again with more rows, up to 1,000, to include more.
                </Text>
            )}
            <BoundsNotice bounds={page.bounds} className="mt-3" />
        </>
    );
}

/** The report's filters as the page's query string, for the way back to the page it came from. */
export function backQuery(report: Report): string {
    const query = new URLSearchParams();

    for (const filter of report.filters) {
        if (filter.key !== 'rows' && !(filter.key === 'range' && filter.value === 'all')) query.set(filter.key, filter.value);
    }

    const text = query.toString();

    return text === '' ? '' : `?${text}`;
}
