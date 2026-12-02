import type { Table } from '../../contracts/spinto';
import type { Workers } from './types';

/* Hand-built in the shape of the observation contract, provenance `fixture`: presentation only. */
export const table: Table = {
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

export const workers: Workers = {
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
