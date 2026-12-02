import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, screen, waitFor, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Report } from '../../contracts/spinto';
import RunReport from '../../pages/Reports/Run';
import RunsIndex from '../../pages/Runs/Index';
import { failedRun, panel, run, runsTable } from '../../test/fixtures';
import { renderPage } from '../../test/render';
import { LEFT_OUT } from '../ui';
import { completedRun, cutRun } from '../workflows/testing/fixtures';
import { exportUrl, reportSections } from './sections';

// Base UI's checkbox dispatches a PointerEvent on click, which jsdom lacks.
globalThis.PointerEvent ??= MouseEvent as unknown as typeof PointerEvent;

afterEach(() => {
    vi.restoreAllMocks();
    document.documentElement.classList.remove('dark');
});

describe('the sections an export offers', () => {
    it('are the ones src/exports/mod.rs lists, in its order, with its defaults', () => {
        const rust = readFileSync(resolve(__dirname, '../../../../src/exports/mod.rs'), 'utf8');
        const list = (name: string) => {
            const block = new RegExp(`pub const ${name}: \\[SectionSpec; \\d+\\] =\\s*\\[([\\s\\S]*?)\\];`).exec(rust)?.[1] ?? '';

            return [...block.matchAll(/spec\((?:"(\w+)"|(PAYLOADS)), "([^"]+)", (true|false)\)/g)].map(([, key, payloads, label, on]) => ({
                key: key ?? payloads!.toLowerCase(),
                label,
                default: on === 'true',
            }));
        };

        expect(reportSections.run).toEqual(list('RUN_SECTIONS'));
        expect(reportSections.runs).toEqual(list('LIST_SECTIONS'));
        expect(reportSections.queues).toEqual(list('QUEUE_SECTIONS'));
        expect(reportSections.environment).toEqual(list('ENVIRONMENT_SECTIONS'));
    });

    it('word a left-out payload as the server does, so it reads "left out"', () => {
        const rust = readFileSync(resolve(__dirname, '../../../../src/exports/mod.rs'), 'utf8');

        expect(/pub const LEFT_OUT: &str =\s*"([^"]+)"/.exec(rust)?.[1]).toMatch(new RegExp(`^${LEFT_OUT}`));
    });

    it('ask the server for the printable page or the download, with the filters that have a value', () => {
        expect(exportUrl('/spinto', { kind: 'run', runId: 'a b', format: 'json', sections: ['graph', 'payloads'] })).toBe(
            '/spinto/reports/run/a%20b?format=json&sections=graph%2Cpayloads',
        );
        expect(
            exportUrl('/spinto', { kind: 'failures', format: 'pdf', sections: ['runs'], filters: { status: null, workflow: ' customers.onboard ', search: '' }, rows: 500 }),
        ).toBe('/spinto/reports/failures?sections=runs&workflow=customers.onboard&rows=500');
        expect(exportUrl('', { kind: 'environment', format: 'pdf', sections: ['capabilities'], rows: 25 })).toBe('/reports/environment?sections=capabilities');
    });
});

describe('the Export dialog', () => {
    const openDialog = (url = '/spinto/runs?status=failed&workflow=customers.onboard', payloads: 'redacted' | 'hidden' = 'redacted', attribute: string | null = null) => {
        panel.payloads = payloads;
        renderPage(
            'Runs/Index',
            RunsIndex,
            {
                table: runsTable({ status: 'failed', workflow: 'customers.onboard' }),
                filters: { status: 'failed', workflow: 'customers.onboard', search: null, attribute, range: null, cursor: null, perPage: 25 },
                pollSeconds: 0,
                rows: { state: 'ok', value: { items: [run(), failedRun], perPage: 25, nextCursor: null, total: { state: 'value', value: 2 } } },
            },
            url,
        );
        fireEvent.click(screen.getByRole('button', { name: 'Export' }));

        return screen.getByRole('form', { name: 'Export runs' });
    };

    it('starts from PDF, every section the page shows, and the page’s own filters', async () => {
        const open = vi.spyOn(window, 'open').mockReturnValue(null);
        const form = openDialog();

        expect(within(form).getByRole('radio', { name: /PDF/ }).getAttribute('aria-checked')).toBe('true');
        expect(within(form).getByRole('checkbox', { name: 'Summary' }).getAttribute('aria-checked')).toBe('true');
        expect(within(form).getByRole('checkbox', { name: 'Runs' }).getAttribute('aria-checked')).toBe('true');

        fireEvent.submit(form);

        await waitFor(() =>
            expect(open).toHaveBeenCalledWith('/spinto/reports/runs?sections=summary%2Cruns&status=failed&workflow=customers.onboard&rows=100', '_blank', 'noopener'),
        );
        panel.payloads = 'redacted';
    });

    it('keeps the attribute filter the page applies from its address', async () => {
        const open = vi.spyOn(window, 'open').mockReturnValue(null);
        const form = openDialog('/spinto/runs?status=failed&workflow=customers.onboard&attribute=customer%3D1', 'redacted', 'customer=1');

        expect((within(form).getByRole('textbox', { name: 'Attribute' }) as HTMLInputElement).value).toBe('customer=1');
        fireEvent.submit(form);

        await waitFor(() =>
            expect(open).toHaveBeenCalledWith(
                '/spinto/reports/runs?sections=summary%2Cruns&status=failed&workflow=customers.onboard&attribute=customer%3D1&rows=100',
                '_blank',
                'noopener',
            ),
        );
    });

    it('downloads JSON of the sections left ticked', async () => {
        const followed: string[] = [];
        vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
            if (this.hasAttribute('download')) followed.push(this.getAttribute('href')!);
        });
        const form = openDialog();

        fireEvent.click(within(form).getByRole('radio', { name: /JSON/ }));
        fireEvent.click(within(form).getByRole('checkbox', { name: 'Summary' }));
        await waitFor(() => expect(within(form).getByRole('checkbox', { name: 'Summary' }).getAttribute('aria-checked')).toBe('false'));
        fireEvent.submit(form);

        await waitFor(() => expect(followed).toEqual(['/spinto/reports/runs?format=json&sections=runs&status=failed&workflow=customers.onboard&rows=100']));
    });
});

function runReport(overrides: Partial<Report> = {}): Report {
    const detail = completedRun();

    return {
        contractVersion: 'spinto.v1',
        kind: 'run',
        title: 'customers.onboard run',
        application: 'Onboarding',
        readAt: detail.run.provenance.readAt,
        filters: [],
        sections: [
            { key: 'graph', label: 'Execution graph', reason: null },
            { key: 'timeline', label: 'Timeline', reason: null },
            { key: 'entries', label: 'Journal', reason: null },
        ],
        omitted: [{ key: 'payloads', label: 'Payloads', reason: 'Off unless the export includes them.' }],
        payloads: 'redacted',
        provenance: [detail.run.provenance],
        records: { run: detail.run, error: detail.error, contextKeys: detail.contextKeys, graph: detail.graph, timeline: detail.timeline, entries: detail.entries, facts: detail.facts },
        ...overrides,
    };
}

describe('the printable run report', () => {
    it('replaces the shell with a light Letter sheet that says what it holds and leaves out', () => {
        document.documentElement.classList.add('dark');
        renderPage('Reports/Run', RunReport, { report: runReport() }, '/spinto/reports/run/019ad2f4?sections=graph,timeline,entries');

        expect(document.documentElement.classList.contains('dark')).toBe(false);
        expect(screen.queryByRole('navigation', { name: 'Spinto' })).toBeNull();
        expect(screen.getByRole('heading', { level: 1, name: 'customers.onboard run' })).toBeTruthy();
        expect(document.querySelector('[data-omitted="payloads"]')?.textContent).toBe('Payloads: Off unless the export includes them.');
        expect(screen.getByRole('button', { name: 'Save as PDF' })).toBeTruthy();
        expect(screen.getByRole('link', { name: 'JSON' }).getAttribute('href')).toBe('/spinto/reports/run/019ad2f4?sections=graph%2Ctimeline%2Centries&format=json');
    });

    it('draws the graph top to bottom, and keeps both its images in the menu', () => {
        renderPage('Reports/Run', RunReport, { report: runReport() }, '/spinto/reports/run/019ad2f4');

        const image = document.querySelector<HTMLImageElement>('img[data-image="graph"]');
        expect(image?.getAttribute('alt')).toMatch(/^In the order the store recorded them: /);
        expect(document.querySelector('[data-graph-list]')).toBeNull();
        expect(screen.getByRole('button', { name: 'Save the execution graph as an image' })).toBeTruthy();
    });

    it('lists the entries of a graph too wide for the page even top to bottom', () => {
        const detail = completedRun();
        const lanes = Array.from({ length: 6 }, (_, lane) => ({ ...detail.graph.nodes[1]!, id: `step:lane ${lane}`, label: `lane ${lane}`, column: 1, lane }));
        const graph = { ...detail.graph, nodes: [detail.graph.nodes[0]!, ...lanes], edges: [] };
        renderPage('Reports/Run', RunReport, { report: runReport({ records: { ...runReport().records, graph } }) }, '/spinto/reports/run/019ad2f4');

        expect(document.querySelector('img[data-image="graph"]')).toBeNull();
        expect(document.querySelector('[data-graph-list]')?.textContent).toMatch(/wider than a Letter page even top to bottom/);
    });

    it('includes the graph and timeline images and the journal, with the payloads left out in words', () => {
        const detail = completedRun();
        const graph = { ...detail.graph, nodes: detail.graph.nodes.filter((node) => node.column <= 2) };
        graph.edges = graph.edges.filter((edge) => graph.nodes.some((node) => node.id === edge.to));
        renderPage('Reports/Run', RunReport, { report: runReport({ records: { ...runReport().records, graph } }) }, '/spinto/reports/run/019ad2f4');

        const image = document.querySelector<HTMLImageElement>('img[data-image="graph"]');
        expect(image?.getAttribute('src')).toMatch(/^data:image\/svg\+xml/);
        expect(image?.getAttribute('alt')).toMatch(/^In the order the store recorded them: /);
        expect(document.querySelectorAll('img[data-image="timeline"]').length).toBeGreaterThan(0);
        expect(screen.getByRole('table', { name: 'Journal entries, in order' })).toBeTruthy();
        expect(screen.getAllByText(/Left out of this export/).length).toBeGreaterThan(0);
        // Left out, not redacted: the export didn't include the payloads, nothing redacted them.
        const leftOut = [...document.querySelectorAll('[data-known="redacted"]')].map((node) => node.textContent);
        expect(leftOut.length).toBeGreaterThan(0);
        for (const text of leftOut) expect(text).toMatch(/^left out/);
        expect(document.querySelector('[data-report-section="attempts"]')).toBeNull();
    });

    it('says in each section that the journal was cut, whichever sections the report has', () => {
        const detail = cutRun();
        detail.entries = detail.entries.slice(-1);
        const { run, facts, error, contextKeys } = detail;

        for (const key of ['graph', 'timeline', 'entries', 'payloads'] as const) {
            const records = { run, facts, error, contextKeys, entries: detail.entries, ...(key === 'graph' && { graph: detail.graph }), ...(key === 'timeline' && { timeline: detail.timeline }) };
            const { unmount } = renderPage('Reports/Run', RunReport, { report: runReport({ sections: [{ key, label: key, reason: null }], records }) }, '/spinto/reports/run/019ad2f4');
            const sections = [...document.querySelectorAll('[data-report-section]')];

            expect(sections.map((section) => section.getAttribute('data-report-section')).sort()).toEqual([key, 'details'].sort());
            for (const section of sections) expect(section.textContent).toContain("3 earlier entries weren't read");
            expect(document.body.textContent).not.toContain('Each entry the runtime recorded');
            // A quiet stretch is drawn only where every entry was read.
            for (const image of document.querySelectorAll<HTMLImageElement>('img[data-image="timeline"]')) expect(decodeURIComponent(image.src)).not.toMatch(/[Nn]o entry was in progress|[Nn]othing recorded/);
            unmount();
        }
    });

    it('prints the run’s facts, and what was missing from its records', () => {
        const { facts } = cutRun();
        renderPage('Reports/Run', RunReport, { report: runReport({ records: { ...runReport().records, facts } }) }, '/spinto/reports/run/019ad2f4');

        expect(document.querySelectorAll('[data-run-facts] [data-fact]')).toHaveLength(6);
        expect(document.querySelector('[data-run-facts] [data-gap-kind="readLimit"]')?.textContent).toContain("3 earlier entries weren't read");
        expect(document.querySelector('[data-run-facts-list]')?.textContent).toContain(facts.reconciliation.detail.split('`')[2]);
    });
});
