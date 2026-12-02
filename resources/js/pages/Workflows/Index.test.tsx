import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { readError, workflow, workflowsTable } from '../../test/fixtures';
import { renderPage } from '../../test/render';
import WorkflowsIndex from './Index';

describe('Workflows', () => {
    it('lists each workflow with its runs by status and the steps runs reached', () => {
        renderPage('Workflows/Index', WorkflowsIndex, { table: workflowsTable, pollSeconds: 0, rows: { state: 'ok', value: { items: [workflow], bounds: [] } } }, '/spinto/workflows');

        const table = screen.getByRole('table', { name: 'Workflows, by name' });
        const [, row] = within(table).getAllByRole('row');

        expect(within(row!).getByRole('link', { name: 'customers.onboard' }).getAttribute('href')).toBe('/spinto/runs?workflow=customers.onboard');
        expect(within(row!).getByText('48')).toBeTruthy();
        expect(within(row!).getByText('completed')).toBeTruthy();
        expect(within(row!).getByRole('list', { name: 'Steps observed in runs' })).toBeTruthy();
        // Five steps shown, the other two on hover.
        expect(within(row!).getByRole('button', { name: '2 more' })).toBeTruthy();
    });

    it('explains a store it couldn’t read', () => {
        renderPage('Workflows/Index', WorkflowsIndex, { table: workflowsTable, pollSeconds: 0, rows: readError }, '/spinto/workflows');

        expect(screen.getByText(/couldn’t read runs/)).toBeTruthy();
        expect(screen.queryByRole('table')).toBeNull();
    });
});
