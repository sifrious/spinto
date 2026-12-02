import { render, screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { Table } from '../../contracts/spinto';
import { inWords, WorkersTable } from './Workers';
import type { Workers } from './types';

/* Hand-built in the shape of the observation contract, provenance `fixture`: presentation only. */
const table: Table = {
    resource: 'workers',
    columns: [
        { key: 'host', label: 'Process', kind: 'text', hiddenBelow: null },
        { key: 'liveness', label: 'Status', kind: 'status', hiddenBelow: null },
        { key: 'queues', label: 'Queues', kind: 'text', hiddenBelow: 'sm' },
        { key: 'connection', label: 'Connection', kind: 'text', hiddenBelow: 'md' },
        { key: 'lastSeenAt', label: 'Last check-in', kind: 'timestamp', hiddenBelow: null },
    ],
    filters: [],
    emptyState: { heading: 'No workers have checked in', body: 'A queue:work process checks in once Spinto is installed in it.' },
    recordKey: 'pid',
    recordUrl: '',
};

const workers: Workers = {
    checkInSeconds: 30,
    workers: [
        {
            host: 'web-1',
            pid: 4182,
            startedAt: '2026-12-02T09:00:00Z',
            connection: 'database',
            queues: ['high', 'default'],
            lastSeenAt: '2026-12-02T09:59:50Z',
            liveness: 'seen',
            notSeenAfter: '2026-12-02T10:00:50Z',
            source: 'observation',
        },
        {
            host: 'web-2',
            pid: 77,
            startedAt: '2026-12-02T08:00:00Z',
            connection: 'database',
            queues: ['default'],
            lastSeenAt: '2026-12-02T09:40:00Z',
            liveness: 'notSeen',
            notSeenAfter: '2026-12-02T09:41:00Z',
            source: 'observation',
        },
    ],
    provenance: { source: 'fixture', store: 'spinto', connection: null, table: 'spinto_worker_sightings', key: null, readAt: '2026-12-02T10:00:00Z' },
};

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
