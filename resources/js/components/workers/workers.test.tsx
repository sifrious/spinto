import { render, screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { table, workers } from './testing';
import { inWords, WorkersTable } from './Workers';

describe('workers', () => {
    it('words a check-in interval', () => {
        expect([1, 30, 60, 90, 120].map(inWords)).toEqual(['1 second', '30 seconds', '1 minute', '90 seconds', '2 minutes']);
    });

    it('lists each process as Spinto observed it, seen or not seen, with its queues in order', () => {
        render(<WorkersTable table={table} workers={workers} cloud={{ state: 'unsupported', reason: 'not on Laravel Cloud' }} />);

        expect(screen.getByText('observed by Spinto')).toBeTruthy();
        expect(document.body.textContent).toContain('checks in every 30 seconds');
        expect(document.body.textContent).toContain('hasn’t checked in for 1 minute');

        const rows = within(screen.getByRole('table', { name: 'Worker processes, most recently seen first' })).getAllByRole('row').slice(1);

        expect(rows[0]!.textContent).toContain('web-1 · pid 4182');
        expect(rows[0]!.textContent).toContain('Seen');
        expect(rows[1]!.textContent).toContain('Not seen');
        expect(within(rows[0]!).getByRole('list', { name: 'Queues, in the order the worker works them' }).textContent).toBe('high›default');
        expect(document.querySelector('[data-cloud-pointer]')).toBeNull();
    });

    it('points to Cloud’s worker charts on Cloud, and says when no worker has checked in', () => {
        render(
            <WorkersTable
                table={table}
                workers={{ ...workers, workers: [] }}
                cloud={{ state: 'value', value: { url: 'https://cloud.laravel.com', configured: false, label: 'Open your application, then its environment' } }}
            />,
        );

        expect(document.querySelector('[data-cloud-pointer]')?.textContent).toContain('managed queue workers');
        expect(screen.getByText('No workers have checked in')).toBeTruthy();
    });
});
