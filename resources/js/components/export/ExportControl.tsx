import { Button, Checkbox, Heading, Input, Modal, Radio, Select, Text } from '@fluxui-dev/react';
import { ArrowDownTrayIcon } from '@fluxui-dev/react/icons';
import { usePage } from '@inertiajs/react';
import { useId, useState } from 'react';
import type { Filter, ReportKind, SharedProps } from '../../contracts/spinto';
import { DEFAULT_ROWS, PAYLOADS, ROW_LIMITS, defaultSections, exportUrl, hasRows, reportSections } from './sections';

export type ExportControlProps = {
    kind: ReportKind;
    /** The run, for a run report. */
    runId?: string;
    /** What is exported, for the dialog's heading: "runs", "this run". */
    noun: string;
    /** Every filter the page applies, with its current value (`pageFilters`): the dialog starts from them. */
    filters?: Filter[];
    /** The sections the dialog starts with, when the page shows fewer than the report can hold. */
    sections?: string[];
};

/**
 * The Export button of a page, and its dialog: PDF or JSON, which sections, and the filters, starting from the page's
 * own (SPEC R81). PDF opens the printable report in a new tab; JSON downloads the same report. The server reads the
 * store again through the same gate and payload policy as the page, so an export never shows more than the page.
 */
export function ExportControl({ kind, runId, noun, filters = [], sections }: ExportControlProps) {
    const { spinto } = usePage<SharedProps>().props;
    const base = spinto?.path ?? '/spinto';
    const payloadsAllowed = spinto?.payloads === 'redacted';
    const [open, setOpen] = useState(false);

    return (
        <Modal
            open={open}
            onOpenChange={setOpen}
            className="w-full max-w-lg"
            trigger={
                <Button size="sm" variant="outline" icon={ArrowDownTrayIcon} data-export={kind}>
                    Export
                </Button>
            }
        >
            {open && (
                <ExportForm
                    kind={kind}
                    noun={noun}
                    filters={filters}
                    initialSections={sections ?? defaultSections(kind)}
                    payloadsAllowed={payloadsAllowed}
                    onSubmit={(request) => {
                        const url = exportUrl(base, { kind, runId, ...request });

                        if (request.format === 'pdf') window.open(url, '_blank', 'noopener');
                        else download(url);

                        setOpen(false);
                    }}
                />
            )}
        </Modal>
    );
}

/** Follows a link to a file the server sends as an attachment: the browser saves it and the page stays. */
function download(url: string) {
    const link = document.createElement('a');
    link.href = url;
    link.download = '';
    link.hidden = true;
    document.body.append(link);
    link.click();
    link.remove();
}

type Choice = {
    format: 'pdf' | 'json';
    sections: string[];
    filters: Record<string, string | null>;
    rows: number;
};

export function ExportForm({
    kind,
    noun,
    filters,
    initialSections,
    payloadsAllowed,
    onSubmit,
}: {
    kind: ReportKind;
    noun: string;
    filters: Filter[];
    initialSections: string[];
    payloadsAllowed: boolean;
    onSubmit: (choice: Choice) => void;
}) {
    const [format, setFormat] = useState<'pdf' | 'json'>('pdf');
    const [chosen, setChosen] = useState(() => initialSections.filter((key) => key !== PAYLOADS || payloadsAllowed));
    const [values, setValues] = useState<Record<string, string | null>>(() => Object.fromEntries(filters.map((filter) => [filter.key, filter.value])));
    const [rows, setRows] = useState(DEFAULT_ROWS);
    const offered = reportSections[kind].filter((section) => section.key !== PAYLOADS || payloadsAllowed);
    const hidesPayloads = !payloadsAllowed && reportSections[kind].some((section) => section.key === PAYLOADS);
    const heading = useId();

    return (
        <form
            className="space-y-6"
            aria-labelledby={heading}
            data-export-form={kind}
            onSubmit={(event) => {
                event.preventDefault();
                // Keep the report's order, whatever order the boxes were ticked in.
                onSubmit({
                    format,
                    sections: offered.map((section) => section.key).filter((key) => chosen.includes(key)),
                    filters: values,
                    rows,
                });
            }}
        >
            <div className="space-y-1">
                <Heading id={heading} size="lg" level={2}>
                    Export {noun}
                </Heading>
                <Text size="sm">Spinto reads the store again now, through the same access check and payload policy as this page.</Text>
            </div>

            <Radio.Group label="Format" value={format} onValueChange={(value) => setFormat(value as 'pdf' | 'json')} variant="cards" className="grid grid-cols-2 gap-3">
                <Radio value="pdf" label="PDF" description="A Letter page to print or save as PDF." />
                <Radio value="json" label="JSON" description="The same records as spinto.v1 JSON, as a file." />
            </Radio.Group>

            <Checkbox.Group label="Sections" value={chosen} onValueChange={(value) => setChosen(value as string[])} className="grid grid-cols-2 gap-x-4 gap-y-2">
                {offered.map((section) => (
                    <Checkbox
                        key={section.key}
                        value={section.key}
                        label={section.label}
                        description={section.key === PAYLOADS ? 'After the payload policy. Off unless chosen.' : undefined}
                    />
                ))}
            </Checkbox.Group>
            {hidesPayloads && (
                <Text size="sm" className="-mt-3">
                    <code className="font-mono">SPINTO_PAYLOADS=hidden</code>: Spinto shows no payloads, so no export includes them.
                </Text>
            )}

            {(filters.length > 0 || hasRows(kind)) && (
                <fieldset className="space-y-3">
                    <legend className="text-sm font-medium text-zinc-800 dark:text-white">Filters</legend>
                    <div className="grid grid-cols-2 gap-3">
                        {filters.map((filter) =>
                            filter.kind === 'search' ? (
                                <Input
                                    key={filter.key}
                                    size="sm"
                                    label={filter.label}
                                    name={filter.key}
                                    value={values[filter.key] ?? ''}
                                    onChange={(event) =>
                                        setValues((current) => ({
                                            ...current,
                                            [filter.key]: event.target.value,
                                        }))
                                    }
                                />
                            ) : (
                                <Select
                                    key={filter.key}
                                    size="sm"
                                    label={filter.label}
                                    name={filter.key}
                                    value={values[filter.key] ?? ''}
                                    onValueChange={(value) =>
                                        setValues((current) => ({
                                            ...current,
                                            [filter.key]: value || null,
                                        }))
                                    }
                                >
                                    <Select.Option value="">Any</Select.Option>
                                    {filter.options.map((option) => (
                                        <Select.Option key={option.value} value={option.value}>
                                            {option.label}
                                        </Select.Option>
                                    ))}
                                    {filter.value && !filter.options.some((option) => option.value === filter.value) && (
                                        <Select.Option value={filter.value}>{filter.value}</Select.Option>
                                    )}
                                </Select>
                            ),
                        )}
                        {hasRows(kind) && (
                            <Select size="sm" label="Rows" name="rows" value={String(rows)} onValueChange={(value) => setRows(Number(value))}>
                                {ROW_LIMITS.map((limit) => (
                                    <Select.Option key={limit} value={String(limit)}>
                                        {`Newest ${new Intl.NumberFormat('en').format(limit)}`}
                                    </Select.Option>
                                ))}
                            </Select>
                        )}
                    </div>
                </fieldset>
            )}

            <div className="flex items-center justify-end gap-2">
                <Modal.Close>
                    <Button size="sm" variant="ghost">
                        Cancel
                    </Button>
                </Modal.Close>
                <Button size="sm" type="submit" variant="primary" icon={ArrowDownTrayIcon} disabled={chosen.length === 0}>
                    {format === 'pdf' ? 'Open printable report' : 'Download JSON'}
                </Button>
            </div>
        </form>
    );
}
