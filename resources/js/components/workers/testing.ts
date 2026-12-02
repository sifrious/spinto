import recorded from '../../../../tests/fixtures/observations.workers.json';
import type { Action, Table } from '../../contracts/spinto';
import type { Workers } from './types';

/*
 * The worker list as the observer recorded it for a real worker that stopped and one that kept checking in, from
 * tests/fixtures/observations.workers.json. These prove how the list is drawn, never what the observer records.
 */
export const table: Table = {
    resource: 'workers',
    columns: [
        { key: 'host', label: 'Process', kind: 'text', hiddenBelow: null },
        { key: 'liveness', label: 'Status', kind: 'status', hiddenBelow: null },
        { key: 'lastSeenAt', label: 'Last check-in', kind: 'timestamp', hiddenBelow: null },
        { key: 'queues', label: 'Queues', kind: 'text', hiddenBelow: 'sm' },
        { key: 'connection', label: 'Connection', kind: 'text', hiddenBelow: 'md' },
        { key: 'startedAt', label: 'Started', kind: 'timestamp', hiddenBelow: 'lg' },
    ],
    filters: [],
    emptyState: {
        heading: 'No worker has checked in',
        body: 'Each `queue:work` process checks in when it starts and every 30 seconds after, once Spinto is installed in the application it runs.',
    },
    recordKey: 'pid',
    recordUrl: '',
};

export function workers(): Workers {
    return structuredClone(recorded) as Workers;
}

const command = (key: string, label: string, cli: string): Action => ({
    key,
    label,
    enabled: false,
    disabledReason: 'Spinto is read-only. Run the command instead.',
    cliEquivalent: cli,
});

/** What `queues::derive::worker_actions` gives for the recorded workers, who all work `database:default`. */
export const actions: Action[] = [
    command('restart', 'Restart every worker after its current job', 'queue:restart'),
    command('pause-all', 'Pause every queue', 'queue:pause --all'),
    command('continue-all', 'Continue every queue that queue:pause --all paused', 'queue:continue --all'),
    command('pause:database:default', 'Pause database:default', 'queue:pause database:default'),
    command('continue:database:default', 'Continue database:default', 'queue:continue database:default'),
];
