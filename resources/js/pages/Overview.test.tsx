import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { coarse } from '../components/traces/testing';
import { overviewData, readError, runsTable } from '../test/fixtures';
import { renderPage } from '../test/render';
import Overview, { type OverviewPageProps } from './Overview';

const ranges = [
    { value: '1h', label: '1h', count: null },
    { value: '24h', label: '24h', count: null },
    { value: '7d', label: '7d', count: null },
    { value: '30d', label: '30d', count: null },
    { value: 'all', label: 'All', count: null },
];

const props = (overview: OverviewPageProps['overview']): Omit<OverviewPageProps, 'spinto'> => ({
    range: '24h',
    ranges,
    pollSeconds: 0,
    runsTable: { ...runsTable(), filters: [] },
    failuresTable: { ...runsTable(), resource: 'failures', filters: [] },
    overview,
});

describe('Overview', () => {
    it('shows the counts now and in the range, durations, recent runs and what the numbers count', () => {
        renderPage('Overview', Overview as never, props({ state: 'ok', value: overviewData }), '/spinto');

        const now = screen.getByRole('region', { name: 'Right now' });
        const inRange = screen.getByRole('region', { name: 'Created in the last 24 hours' });

        expect(within(now).getByText('Running')).toBeTruthy();
        expect(within(now).getByText('Retry scheduled')).toBeTruthy();
        expect(within(inRange).getByText('Failed')).toBeTruthy();
        expect(within(inRange).getByText('40')).toBeTruthy();
        expect(within(inRange).getByText('Cancelled')).toBeTruthy();

        const durations = screen.getByRole('region', { name: 'Durations' });

        expect(within(durations).getByText('1.2s')).toBeTruthy();
        expect(within(durations).getByText('18.0s')).toBeTruthy();
        expect(within(durations).getByText('2m 03s')).toBeTruthy();

        expect(screen.getByRole('table', { name: 'Recent failures' })).toBeTruthy();
        expect(screen.getByRole('table', { name: 'Recent runs' })).toBeTruthy();
        expect(screen.getByRole('table', { name: 'Runs of each workflow, by status' })).toBeTruthy();
        expect(screen.getByText('About these numbers')).toBeTruthy();
        expect(screen.getByText(/Durations are from creation to finish/)).toBeTruthy();

        const nav = screen.getByRole('navigation', { name: 'Spinto' });
        expect(within(nav).getByRole('link', { name: /Overview/ }).getAttribute('aria-current')).toBe('page');
        expect(within(nav).getByRole('link', { name: /Runs/ }).getAttribute('aria-current')).toBeNull();
    });

    it('never shows the size of a sample as the number of finished runs', () => {
        const sampled = { ...overviewData, overview: { ...overviewData.overview, durations: { ...overviewData.overview.durations, count: 10_000 }, bounds: [{ ...coarse, id: 'durations', label: 'Durations' }] } };
        renderPage('Overview', Overview as never, props({ state: 'ok', value: sampled }), '/spinto');
        const durations = screen.getByRole('region', { name: 'Durations' });

        expect(durations.textContent).toContain('The newest 10,000 runs that finished in the last 24 hours');
        expect(within(durations).queryByText('Finished runs')).toBeNull();
        expect(within(durations).getByText('Runs measured')).toBeTruthy();
    });

    it('offers the time ranges, with the selected one checked', () => {
        renderPage('Overview', Overview as never, props({ state: 'ok', value: overviewData }), '/spinto');

        const group = screen.getByRole('radiogroup', { name: 'Time range' });

        expect(within(group).getAllByRole('radio')).toHaveLength(5);
        expect(within(group).getByRole('radio', { name: '24h' }).getAttribute('aria-checked')).toBe('true');
    });

    it('paints a placeholder while the counts load', () => {
        renderPage('Overview', Overview as never, props(undefined), '/spinto');

        expect(screen.getByLabelText('Counting runs in the workflow store')).toBeTruthy();
    });

    it('explains a store it couldn’t read', () => {
        renderPage('Overview', Overview as never, props(readError), '/spinto');

        expect(screen.getByText(/couldn’t read runs/)).toBeTruthy();
        expect(screen.getByRole('radiogroup', { name: 'Time range' })).toBeTruthy();
    });
});
