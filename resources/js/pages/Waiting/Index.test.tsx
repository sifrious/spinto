import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { awaitingRun, noFilters, retryRun, sleepingRun, waitingTable } from '@/test/fixtures';
import { renderPage } from '@/test/render';
import WaitingIndex from './Index';

describe('Waiting', () => {
    it('says what each run waits for, and marks planned times as scheduled', () => {
        renderPage(
            'Waiting/Index',
            WaitingIndex,
            {
                table: waitingTable,
                filters: noFilters,
                pollSeconds: 0,
                rows: { state: 'ok', value: { items: [sleepingRun, awaitingRun, retryRun], perPage: 25, nextCursor: null, total: { state: 'value', value: 3 } } },
            },
            '/spinto/waiting',
        );

        const table = screen.getByRole('table', { name: 'Waiting runs, newest first' });
        const [, sleeping, awaiting, retry] = within(table).getAllByRole('row');

        expect(within(sleeping!).getByText('cool_off')).toBeTruthy();
        expect(within(sleeping!).getByText(/^scheduled in/)).toBeTruthy();

        expect(within(awaiting!).getByText('manager_approval')).toBeTruthy();
        expect(within(awaiting!).getByText(/not resumed yet/)).toBeTruthy();

        expect(within(retry!).getByText('charge_card')).toBeTruthy();
        expect(within(retry!).getByText(/after 2 tries/)).toBeTruthy();
        expect(within(retry!).getByText(/^scheduled in/)).toBeTruthy();
    });

    it('says when nothing is waiting', () => {
        renderPage(
            'Waiting/Index',
            WaitingIndex,
            { table: waitingTable, filters: noFilters, pollSeconds: 0, rows: { state: 'ok', value: { items: [], perPage: 25, nextCursor: null, total: { state: 'value', value: 0 } } } },
            '/spinto/waiting',
        );

        expect(screen.getByRole('heading', { name: 'Nothing is waiting' })).toBeTruthy();
    });
});
