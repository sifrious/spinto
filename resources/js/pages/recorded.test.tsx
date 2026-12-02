import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { Overview as OverviewRecord, Paginated, RunSummary, WorkflowDefinition } from '../contracts/spinto';
import { noFilters, overviewData, runsTable, workflowsTable } from '../test/fixtures';
import { renderPage } from '../test/render';
import recordedOverview from '../../../tests/fixtures/overview.json';
import recordedRuns from '../../../tests/fixtures/runs.page.json';
import recordedWorkflows from '../../../tests/fixtures/workflows.json';
import Overview from './Overview';
import RunsIndex from './Runs/Index';
import WorkflowsIndex from './Workflows/Index';

// The reader's output for runs a real worker advanced on Postgres (tests/fixtures/, written by the reader's tests).
// These check that pages take the records as the reader writes them; they don't check the reader.
const runs = recordedRuns as unknown as Paginated<RunSummary>;
const overview = recordedOverview as unknown as OverviewRecord;
const workflows = recordedWorkflows as unknown as WorkflowDefinition[];

describe('pages with recorded reader output', () => {
    it('lists recorded runs', () => {
        renderPage('Runs/Index', RunsIndex, { table: runsTable(), filters: noFilters, pollSeconds: 0, rows: { state: 'ok', value: runs } }, '/spinto/runs');

        const table = screen.getByRole('table', { name: 'Runs, newest first' });

        expect(within(table).getAllByRole('row')).toHaveLength(runs.items.length + 1);
        expect(within(table).getAllByText('customers.onboard').length).toBe(runs.items.filter((run) => run.workflow === 'customers.onboard').length);
    });

    it('shows a recorded overview and what its numbers count', () => {
        renderPage(
            'Overview',
            Overview as never,
            {
                range: '24h',
                ranges: [{ value: '24h', label: '24h', count: null }],
                pollSeconds: 0,
                runsTable: { ...runsTable(), filters: [] },
                failuresTable: { ...runsTable(), filters: [] },
                overview: { state: 'ok', value: { ...overviewData, overview } },
            },
            '/spinto',
        );

        for (const line of overview.aggregation) expect(screen.getByText(line)).toBeTruthy();

        const totals = screen.getByRole('table', { name: 'Runs of each workflow, by status' });
        const statuses = within(totals).getAllByRole('columnheader').map((header) => header.textContent);

        // Statuses no workflow has runs in get no column.
        expect(statuses).not.toContain('Pending');
    });

    it('lists recorded workflows', () => {
        renderPage('Workflows/Index', WorkflowsIndex, { table: workflowsTable, pollSeconds: 0, rows: { state: 'ok', value: { items: workflows, bounds: [] } } }, '/spinto/workflows');

        const table = screen.getByRole('table', { name: 'Workflows, by name' });

        for (const workflow of workflows) expect(within(table).getByRole('link', { name: workflow.name })).toBeTruthy();
    });
});
