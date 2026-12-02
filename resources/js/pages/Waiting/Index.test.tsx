import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { awaitingRun, noFilters, retryRun, sleepingRun, waitingTable } from '../../test/fixtures';
import { renderPage } from '../../test/render';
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
        expect(within(sleeping!).getByText('wakes in 4 minutes')).toBeTruthy();
        expect(within(sleeping!).getByText('scheduled')).toBeTruthy();

        expect(within(awaiting!).getByText('manager_approval')).toBeTruthy();
        expect(within(awaiting!).getByText(/not resumed yet/)).toBeTruthy();

        expect(within(retry!).getByText('charge_card')).toBeTruthy();
        expect(within(retry!).getByText(/after 2 tries/)).toBeTruthy();
        expect(within(retry!).getByText('next try in 30 seconds')).toBeTruthy();
    });

    it('marks a planned time that passed without the store recording it as overdue', () => {
        renderPage(
            'Waiting/Index',
            WaitingIndex,
            {
                table: waitingTable,
                filters: noFilters,
                pollSeconds: 0,
                rows: { state: 'ok', value: { items: [{ ...sleepingRun, wakeAt: { state: 'value', value: '2026-12-01T11:55:00Z' } }], perPage: 25, nextCursor: null, total: { state: 'value', value: 1 } } },
            },
            '/spinto/waiting',
        );

        const table = screen.getByRole('table', { name: 'Waiting runs, newest first' });

        expect(within(table).getByText('wake was due 5 minutes ago')).toBeTruthy();
        expect(within(table).getByRole('button', { name: 'overdue' })).toBeTruthy();
    });

    it('says an overdue or resumed run waits for a worker, with its badge', () => {
        const overdue = { ...sleepingRun, activity: 'overdue' as const, wakeAt: { state: 'value' as const, value: '2026-12-01T11:55:00Z' } };
        const resumed = { ...awaitingRun, activity: 'awaitingWorker' as const, currentEntry: { state: 'value' as const, value: { id: 'e3', index: 2, kind: 'wait' as const, name: 'manager_approval', status: 'pending' as const } } };

        renderPage(
            'Waiting/Index',
            WaitingIndex,
            {
                table: waitingTable,
                filters: noFilters,
                pollSeconds: 0,
                rows: { state: 'ok', value: { items: [overdue, resumed], perPage: 25, nextCursor: null, total: { state: 'value', value: 2 } } },
            },
            '/spinto/waiting',
        );

        const [, late, waiting] = within(screen.getByRole('table', { name: 'Waiting runs, newest first' })).getAllByRole('row');

        expect(within(late!).getByText('Overdue')).toBeTruthy();
        expect(late!.textContent).toContain('A worker to wake it at cool_off');
        expect(within(late!).getByText('wake was due 5 minutes ago')).toBeTruthy();
        expect(within(waiting!).getByText('Resumed, waiting for a worker')).toBeTruthy();
        expect(waiting!.textContent).toContain('A worker to read the resumed manager_approval');
        expect(waiting!.textContent).toContain('resumed, not read yet');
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
