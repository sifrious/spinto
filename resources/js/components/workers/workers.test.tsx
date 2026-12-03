import { render, screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import WorkersIndex from '../../pages/Workers/Index';
import { renderPage } from '../../test/render';
import { actions, table, workers } from './testing';
import { inWords, WorkersTable } from './Workers';

describe('workers', () => {
    it('words a check-in interval', () => {
        expect([1, 30, 60, 90, 120].map(inWords)).toEqual(['1 second', '30 seconds', '1 minute', '90 seconds', '2 minutes']);
    });

    it('lists each process the observer recorded, seen or not seen, with its last check-in and queues', () => {
        render(<WorkersTable table={table} workers={workers()} cloud={{ state: 'unsupported', reason: 'not on Laravel Cloud' }} />);

        expect(screen.getByText('observed by Spinto')).toBeTruthy();
        expect(document.body.textContent).toContain('checks in every 30 seconds');
        expect(document.body.textContent).toContain('hasn’t checked in for 1 minute');

        const rows = within(screen.getByRole('table', { name: 'Worker processes, most recently seen first' })).getAllByRole('row').slice(1);

        expect(rows).toHaveLength(2);
        expect(rows[0]!.textContent).toContain(`worker-host · pid ${workers().workers[0]!.pid}`);
        expect(rows[0]!.textContent).toContain('Seen');
        expect(rows[1]!.textContent).toContain('Not seen');
        expect(within(rows[0]!).getByRole('list', { name: 'Queues, in the order the worker works them' }).textContent).toBe('default');
        expect(document.querySelector('[data-cloud-pointer]')).toBeNull();

        // Worker rows link nowhere, so the area the table scrolls in is itself focusable and named for keyboards.
        const scrollArea = screen.getByRole('region', { name: 'Workers table, scrollable' });
        expect(scrollArea.getAttribute('tabindex')).toBe('0');
        expect(scrollArea.contains(screen.getByRole('table', { name: 'Worker processes, most recently seen first' }))).toBe(true);
    });

    it('points to Cloud’s worker charts on Cloud, and says when no worker has checked in', () => {
        render(
            <WorkersTable
                table={table}
                workers={{ ...workers(), workers: [] }}
                cloud={{ state: 'value', value: { url: 'https://cloud.laravel.com', configured: false, label: 'Queue workers and their charts' } }}
            />,
        );

        expect(document.querySelector('[data-cloud-pointer]')?.textContent).toContain('managed queue workers');
        expect(screen.getByText('No worker has checked in')).toBeTruthy();
    });

    it('gives the restart, pause and continue commands to copy, and nothing to click that acts', () => {
        renderPage('Workers/Index', WorkersIndex, { table, pollSeconds: 0, workers: { state: 'ok', value: workers() }, actions, cloud: { state: 'unsupported', reason: 'not on Laravel Cloud' } }, '/spinto/workers');

        const commands = [...document.querySelectorAll('[data-command]')].map((node) => node.getAttribute('data-command'));

        expect(commands).toEqual(['queue:restart', 'queue:pause --all', 'queue:continue --all', 'queue:pause database:default', 'queue:continue database:default']);
        expect(screen.getByRole('heading', { level: 2, name: 'Commands' })).toBeTruthy();
    });

    it('says why the workers couldn’t be read', () => {
        renderPage(
            'Workers/Index',
            WorkersIndex,
            {
                table,
                pollSeconds: 0,
                workers: { state: 'error', error: { kind: 'storeError', title: 'Spinto couldn’t read the workers', hint: 'Run migrate.', missing: [] } },
                actions: actions.slice(0, 3),
                cloud: { state: 'unsupported', reason: 'not on Laravel Cloud' },
            },
            '/spinto/workers',
        );

        expect(screen.getByText('Spinto couldn’t read the workers')).toBeTruthy();
        expect(document.querySelectorAll('[data-command]')).toHaveLength(3);
    });
});
