import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { failedRun, noFilters, readError, run, runsTable, sleepingRun } from '../../test/fixtures';
import { renderPage } from '../../test/render';
import RunsIndex from './Index';

const page = (rows: Parameters<typeof RunsIndex>[0]['rows'], values: Parameters<typeof runsTable>[0] = {}, url = '/spinto/runs') =>
    renderPage('Runs/Index', RunsIndex, { table: runsTable(values), filters: noFilters, pollSeconds: 0, rows }, url);

describe('Runs', () => {
    it('lists runs in the shell, each linked to its run', () => {
        page({ state: 'ok', value: { items: [run(), failedRun, sleepingRun], perPage: 25, nextCursor: null, total: { state: 'value', value: 3 } } });

        expect(screen.getByRole('heading', { level: 1, name: 'Runs' })).toBeTruthy();
        expect(screen.getByRole('navigation', { name: 'Spinto' })).toBeTruthy();
        expect(screen.getByRole('link', { name: 'Skip to content' })).toBeTruthy();
        expect(screen.getByText('Read-only')).toBeTruthy();

        const table = screen.getByRole('table', { name: 'Runs, newest first' });
        const rows = within(table).getAllByRole('row');

        // The header row, then one row per run.
        expect(rows).toHaveLength(4);
        expect(within(rows[1]!).getByRole('link', { name: /019ad2f4/ }).getAttribute('href')).toBe('/spinto/runs/019ad2f4-7c1e-7b3a-9f10-4c2d8e6a1b07');
        expect(within(rows[2]!).getByText('Failed')).toBeTruthy();
        expect(within(rows[2]!).getByText('SMTP connection refused')).toBeTruthy();
        // A sleeping run shows its activity, not only the runtime's "waiting".
        expect(within(rows[3]!).getByText('Sleeping')).toBeTruthy();
    });

    it('says what a limit left out of the list, and nothing when nothing was', () => {
        const rows = { items: [run()], perPage: 25, nextCursor: null, total: { state: 'unknown' as const, reason: 'not counted' } };
        const bound = { id: 'searchedValues', label: 'Label values', limit: 500, total: rows.total, nextCursor: null, window: null };

        const { unmount } = page({ state: 'ok', value: { ...rows, bounds: [{ ...bound, completeness: 'complete', returned: 3, reason: null }] } });
        expect(document.querySelector('[data-bounds]')).toBeNull();
        unmount();

        page({ state: 'ok', value: { ...rows, bounds: [{ ...bound, completeness: 'partial', returned: 500, reason: 'Search for more of the value.' }] } });
        expect(document.querySelector('[data-bounds]')?.textContent).toBe('Not everything was readLabel values: Search for more of the value.');
    });

    it('stacks when it started, its last activity and a retried entry’s try under the cells beside them', () => {
        const ended = '2026-12-02T01:18:26.000Z';
        const finished = run({ finishedAt: { state: 'value', value: ended }, lastActivityAt: ended });
        const retried = { ...failedRun, finishedAt: { state: 'none' as const }, lastActivityAt: '2026-12-02T01:17:00.000Z' };

        page({ state: 'ok', value: { items: [finished, retried, sleepingRun], perPage: 25, nextCursor: null, total: { state: 'value', value: 3 } } });

        const table = screen.getByRole('table', { name: 'Runs, newest first' });
        const headers = within(table).getAllByRole('columnheader');
        const at = (label: string) => headers.findIndex((header) => header.textContent === label);
        const [, first, second] = within(table).getAllByRole('row').map((row) => within(row).queryAllByRole('cell'));
        const folded = (cell: HTMLElement | undefined, key: string) => cell?.querySelector(`[data-folded="${key}"]`) ?? null;

        // The stacked fields have no column of their own in the table.
        for (const label of ['Tries', 'Started', 'Last activity']) expect(headers[at(label)]!.className).toMatch(/(^|\s)hidden(\s|$)/);

        // Started, under the run, as its own <time> with the instant on hover.
        expect(folded(first![at('Run')], 'createdAt')?.textContent).toMatch(/^started \d+ minutes ago$/);
        expect(folded(first![at('Run')], 'createdAt')?.querySelector('time')?.getAttribute('datetime')).toBe(finished.createdAt);

        // A finished run's last activity is its end, which its duration already counts to.
        expect(folded(first![at('Duration')], 'lastActivityAt')).toBeNull();
        expect(folded(second![at('Duration')], 'lastActivityAt')?.querySelector('time')?.getAttribute('datetime')).toBe('2026-12-02T01:17:00.000Z');
        expect(folded(second![at('Duration')], 'lastActivityAt')?.textContent).toMatch(/^last /);

        // Tries only once there is more than one.
        expect(folded(first![at('Current entry')], 'tries')).toBeNull();
        expect(folded(second![at('Current entry')], 'tries')?.textContent).toBe('try 3');

        // A card on a phone still lists each one on its own line.
        const card = within(screen.getByRole('list', { name: 'Runs, newest first' })).getAllByRole('listitem')[1]!;

        expect(within(card).getByText('Tries')).toBeTruthy();
        expect(within(card).getByText('Started')).toBeTruthy();
        expect(within(card).getByText('Last activity')).toBeTruthy();
        expect(card.querySelector('[data-folded]')).toBeNull();
    });

    it('marks the current page in the navigation', () => {
        page({ state: 'ok', value: { items: [run()], perPage: 25, nextCursor: null, total: { state: 'value', value: 1 } } });

        const nav = screen.getByRole('navigation', { name: 'Spinto' });

        expect(within(nav).getByRole('link', { name: /Runs/ }).getAttribute('aria-current')).toBe('page');
        expect(within(nav).getByRole('link', { name: /Overview/ }).getAttribute('aria-current')).toBeNull();
    });

    it('says which filters emptied the list, and offers to clear them', () => {
        page({ state: 'ok', value: { items: [], perPage: 25, nextCursor: null, total: { state: 'value', value: 0 } } }, { status: 'failed', workflow: 'customers.onboard', range: '24h' }, '/spinto/runs?status=failed&workflow=customers.onboard&range=24h');

        expect(screen.getByRole('heading', { name: 'No failed runs of customers.onboard in the last 24 hours' })).toBeTruthy();
        expect(screen.getAllByRole('button', { name: 'Clear filters' }).length).toBeGreaterThan(0);
    });

    it('shows the table’s own empty state without filters', () => {
        page({ state: 'ok', value: { items: [], perPage: 25, nextCursor: null, total: { state: 'value', value: 0 } } });

        expect(screen.getByRole('heading', { name: 'No runs yet' })).toBeTruthy();
    });

    it('explains a store it couldn’t read instead of failing', () => {
        page(readError);

        expect(screen.getByText('Spinto couldn’t read runs from the workflow store')).toBeTruthy();
        expect(screen.getByText(/Check that the database is reachable/)).toBeTruthy();
        expect(document.querySelector('[data-read-error="storeError"] details')).toBeNull();
        expect(screen.queryByRole('table')).toBeNull();
    });

    it('names the columns a store is missing, and only those', () => {
        page({
            state: 'error',
            error: { kind: 'schema', title: 'The workflow tables are missing what Spinto reads', hint: 'Run the application’s migrations, then reload.', missing: ['workflow_runs.wake_at'] },
        });

        expect(within(screen.getByRole('list', { name: 'Missing columns' })).getAllByRole('listitem').map((item) => item.textContent)).toEqual(['workflow_runs.wake_at']);
    });

    it('pages back and forth with cursors in the URL', () => {
        page(
            { state: 'ok', value: { items: [run()], perPage: 25, nextCursor: '019ad2f4-0000', total: { state: 'unavailable', reason: 'counting is off' } } },
            {},
            '/spinto/runs?cursor=019ad2f9-0000&trail=019ad2fa-0000',
        );

        const pages = screen.getByRole('navigation', { name: 'runs pages' });

        expect(within(pages).getByText('1 shown · page 3')).toBeTruthy();
        expect(within(pages).getByRole('link', { name: /Older/ }).getAttribute('href')).toBe('/spinto/runs?cursor=019ad2f4-0000&trail=019ad2fa-0000%2C019ad2f9-0000');
        expect(within(pages).getByRole('link', { name: /Newer/ }).getAttribute('href')).toBe('/spinto/runs?cursor=019ad2fa-0000');
    });
});
