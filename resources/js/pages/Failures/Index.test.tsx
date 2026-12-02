import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { failedRun, noFilters, readError, runsTable } from '../../test/fixtures';
import { renderPage } from '../../test/render';
import FailuresIndex from './Index';

describe('Failures', () => {
    it('lists failed runs with the error the runtime stored', () => {
        renderPage(
            'Failures/Index',
            FailuresIndex,
            { table: runsTable(), filters: noFilters, pollSeconds: 0, rows: { state: 'ok', value: { items: [failedRun], perPage: 25, nextCursor: null, total: { state: 'value', value: 1 } } } },
            '/spinto/failures',
        );

        expect(screen.getByRole('heading', { level: 1, name: 'Failures' })).toBeTruthy();

        const table = screen.getByRole('table', { name: 'Failed runs, newest first' });

        expect(within(table).getByText('SMTP connection refused')).toBeTruthy();
        expect(within(table).getByText('send_welcome_email')).toBeTruthy();
    });

    it('says when nothing has failed', () => {
        renderPage(
            'Failures/Index',
            FailuresIndex,
            { table: { ...runsTable(), emptyState: { heading: 'No failed runs', body: 'No run in the workflow store has failed.' } }, filters: noFilters, pollSeconds: 0, rows: { state: 'ok', value: { items: [], perPage: 25, nextCursor: null, total: { state: 'value', value: 0 } } } },
            '/spinto/failures',
        );

        expect(screen.getByRole('heading', { name: 'No failed runs' })).toBeTruthy();
        expect(screen.queryByRole('button', { name: 'Clear filters' })).toBeNull();
    });

    it('explains a store it couldn’t read', () => {
        renderPage('Failures/Index', FailuresIndex, { table: runsTable(), filters: noFilters, pollSeconds: 0, rows: readError }, '/spinto/failures');

        expect(screen.getByText(/couldn’t read runs/)).toBeTruthy();
    });
});
