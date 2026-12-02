import { cleanup, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import type { CloudLink, FailedJobs, QueueDepth } from '../../contracts/spinto';
import BatchesIndex from '../../pages/Batches/Index';
import BatchShow from '../../pages/Batches/Show';
import FailedJobsIndex from '../../pages/FailedJobs/Index';
import FailedJobShow from '../../pages/FailedJobs/Show';
import QueuesIndex from '../../pages/Queues/Index';
import { readError } from '../../test/fixtures';
import { renderPage } from '../../test/render';
import { OldestPending, QueueCount, SizeAccuracyWord } from './QueueDepth';
import { BatchProgress } from './Batches';
import { batches, batchesTable, depths, driverStates, failedJobs, failedJobsTable, finished, inProgress, queuesTable } from './testing';

afterEach(cleanup);

const cloudLink: CloudLink = { url: 'https://cloud.laravel.com', configured: false, label: 'Queues, then Failed jobs' };

/** The reader's answer with a `cloud` connection filtered to: Cloud keeps those jobs, so there is no page. */
function keptByCloud(): FailedJobs {
    return {
        ...failedJobs(),
        filters: { connection: 'cloud', queue: null, cursor: null, perPage: null },
        page: { state: 'unsupported', reason: 'Laravel Cloud keeps the failed jobs of the `cloud` connection; the runtime never writes them to `failed_jobs`' },
        cloud: { state: 'value', value: cloudLink },
    };
}

describe('queue counts', () => {
    it('shows an exact count, marks an estimate, and never turns a count the driver doesn’t keep into zero', () => {
        render(
            <ul>
                <li data-testid="exact">
                    <QueueCount count={{ state: 'value', value: 1200 }} accuracy={{ state: 'value', value: 'exact' }} />
                </li>
                <li data-testid="approximate">
                    <QueueCount count={{ state: 'value', value: 12 }} accuracy={{ state: 'value', value: 'approximate' }} />
                </li>
                <li data-testid="sync">
                    <QueueCount count={{ state: 'unsupported', reason: 'the `sync` driver keeps no jobs' }} accuracy={{ state: 'unsupported', reason: 'the `sync` driver keeps no jobs' }} />
                </li>
            </ul>,
        );

        expect(screen.getByTestId('exact').textContent).toBe('1,200');
        expect(screen.getByTestId('approximate').textContent).toBe('≈about 12');
        expect(screen.getByTestId('approximate').querySelector('[data-approximate]')).toBeTruthy();
        expect(screen.getByTestId('sync').textContent).toContain('not reported');
        expect(screen.getByTestId('sync').textContent).not.toContain('0');
    });

    it('words the driver’s accuracy and the oldest pending job', () => {
        render(
            <ul>
                <li data-testid="exact">
                    <SizeAccuracyWord accuracy={{ state: 'value', value: 'exact' }} />
                </li>
                <li data-testid="none">
                    <SizeAccuracyWord accuracy={{ state: 'unsupported', reason: 'the `discard` driver keeps no jobs: it drops them' }} />
                </li>
                <li data-testid="empty">
                    <OldestPending age={{ state: 'none' }} />
                </li>
            </ul>,
        );

        expect(screen.getByTestId('exact').textContent).toContain('Exact');
        expect(screen.getByTestId('none').textContent).toContain('Not reported by this driver');
        expect(screen.getByTestId('empty').textContent).toContain('nothing pending');
    });
});

describe('the queues page', () => {
    it('lists each connection’s queue with the driver’s counts, from a real read', () => {
        renderPage('Queues/Index', QueuesIndex, { table: queuesTable, pollSeconds: 0, rows: depths() }, '/spinto/queues');

        expect(screen.getByRole('heading', { level: 1, name: 'Queues' })).toBeTruthy();
        const table = screen.getByRole('table', { name: 'Queues, by connection' });
        const [, row] = within(table).getAllByRole('row');

        expect(row!.textContent).toContain('default');
        expect(row!.textContent).toContain('database · database driver');
        expect(within(row!).getAllByRole('cell').map((cell) => cell.textContent)).toEqual(expect.arrayContaining(['1', '0', 'Exact']));
        expect(screen.getByRole('link', { name: 'Queues' }).getAttribute('aria-current')).toBe('page');
    });

    it('says which counts are an earlier answer and which driver gave none, and why', () => {
        renderPage('Queues/Index', QueuesIndex, { table: queuesTable, pollSeconds: 0, rows: driverStates() }, '/spinto/queues');

        const rows = within(screen.getByRole('table', { name: 'Queues, by connection' })).getAllByRole('row').slice(1);
        const [fresh, stale, unavailable, unsupported] = rows as [HTMLElement, HTMLElement, HTMLElement, HTMLElement];

        expect(fresh.querySelector('[data-probe], [data-stale]')).toBeNull();

        expect(stale.querySelector('[data-probe="stale"]')?.textContent).toContain('Counts from');
        expect(stale.querySelector('[data-probe="stale"] time')?.getAttribute('datetime')).toBe('2026-12-01T11:52:10.000Z');
        expect(stale.textContent).toContain("The sqs driver didn't answer within 2 seconds.");
        expect(stale.querySelector('[data-stale]')?.textContent).toBe('last known ≈about 1,284');
        expect(within(stale).getByText('Stale')).toBeTruthy();

        expect(unavailable.querySelector('[data-probe="unavailable"]')?.textContent).toBe("The cloud driver didn't answer within 2 seconds.");
        expect(within(unavailable).getByText('Unavailable')).toBeTruthy();
        expect(unavailable.textContent).not.toMatch(/\b0\b/);

        expect(unsupported.textContent).toContain('Not reported by this driver');
    });

    it('marks every count and age of an earlier answer, and none of the driver’s answer now', () => {
        const stale = driverStates()[1]!;
        const age = { state: 'value' as const, value: 90_000 };
        const marks = (rows: QueueDepth[]) => {
            const { unmount } = renderPage('Queues/Index', QueuesIndex, { table: queuesTable, pollSeconds: 0, rows }, '/spinto/queues');
            const marked = [...screen.getByRole('table', { name: 'Queues, by connection' }).querySelectorAll('[data-stale]')].map((mark) => mark.textContent);
            unmount();

            return marked;
        };

        expect(marks([{ ...stale, oldestPendingAgeMs: age }])).toEqual(['last known ≈about 1,284', 'last known ≈about 12', 'last known ≈about 40', 'last known 1m 30s']);
        expect(marks([{ ...stale, oldestPendingAgeMs: { state: 'none' } }]).at(-1)).toBe('last known nothing pending');
        expect(marks([{ ...driverStates()[0]!, oldestPendingAgeMs: age }])).toEqual([]);
    });

    it('reads a record from 0.1.0, which has no probe', () => {
        const rows = depths().map(({ probe: _, ...row }) => row);
        renderPage('Queues/Index', QueuesIndex, { table: queuesTable, pollSeconds: 0, rows }, '/spinto/queues');

        expect(screen.getAllByText('Exact')).not.toHaveLength(0);
        expect(document.querySelector('[data-probe], [data-stale]')).toBeNull();
    });

    it('says when no connection is configured', () => {
        renderPage('Queues/Index', QueuesIndex, { table: queuesTable, pollSeconds: 0, rows: [] }, '/spinto/queues');

        expect(screen.getByText('No queue connections')).toBeTruthy();
    });
});

describe('the failed jobs page', () => {
    it('lists the failed jobs table’s rows, each linking to its job, with the commands for every job', () => {
        renderPage('FailedJobs/Index', FailedJobsIndex, { table: failedJobsTable(), pollSeconds: 0, jobs: { state: 'ok', value: failedJobs() } }, '/spinto/failed-jobs');

        const table = screen.getByRole('table', { name: 'Failed jobs, newest first' });

        expect(within(table).getByRole('link', { name: 'demo.import-contacts' }).getAttribute('href')).toBe('/spinto/failed-jobs/1');
        expect(table.textContent).toContain("row 2 of part 2 of contacts-1796187865 isn't an email address");
        expect(document.querySelector('[data-cloud-pointer]')).toBeNull();

        const commands = screen.getByRole('region', { name: 'For every failed job' });

        expect([...commands.querySelectorAll('[data-command]')].map((command) => command.getAttribute('data-command'))).toEqual(['queue:retry all', 'queue:flush']);
        // Each action is its command and a copy button; nothing on the page retries or deletes.
        expect(within(commands).getAllByRole('button').map((button) => button.getAttribute('aria-label'))).toEqual([
            'Copy the retry every failed job command',
            'Copy the delete every failed job command',
        ]);
    });

    it('offers to clear the filters when none match, instead of saying no job ever failed', () => {
        const jobs = failedJobs();

        jobs.page = { state: 'value', value: { items: [], nextCursor: null, perPage: 25, total: { state: 'value', value: 0 } } };
        renderPage('FailedJobs/Index', FailedJobsIndex, { table: failedJobsTable({ queue: 'emails' }), pollSeconds: 0, jobs: { state: 'ok', value: jobs } }, '/spinto/failed-jobs?queue=emails');

        expect(screen.getByText('No failed jobs with queue “emails”')).toBeTruthy();
        expect(screen.getByText('Nothing matches these filters.')).toBeTruthy();
        expect(screen.getAllByRole('button', { name: 'Clear filters' }).length).toBeGreaterThan(0);
    });

    it('says Laravel Cloud keeps the cloud connection’s failed jobs and links there, never an empty list', () => {
        renderPage('FailedJobs/Index', FailedJobsIndex, { table: failedJobsTable({ connection: 'cloud' }), pollSeconds: 0, jobs: { state: 'ok', value: keptByCloud() } }, '/spinto/failed-jobs?connection=cloud');

        expect(screen.getByText('Kept by Laravel Cloud')).toBeTruthy();
        expect(screen.getByText(/Laravel Cloud keeps the failed jobs of the/).textContent).toMatch(/^Laravel Cloud keeps .*\.$/);
        expect(screen.getByRole('link', { name: /Open in Laravel Cloud/ }).getAttribute('href')).toBe('https://cloud.laravel.com');
        expect(screen.queryByText('No failed jobs')).toBeNull();
        expect(screen.queryByRole('table')).toBeNull();
    });

    it('points to Cloud beside the list when the application also has a cloud connection', () => {
        const jobs = failedJobs();

        jobs.cloud = { state: 'value', value: cloudLink };
        renderPage('FailedJobs/Index', FailedJobsIndex, { table: failedJobsTable(), pollSeconds: 0, jobs: { state: 'ok', value: jobs } }, '/spinto/failed-jobs');

        expect(document.querySelector('[data-cloud-pointer]')?.textContent).toContain('In Cloud: Queues, then Failed jobs.');
        expect(screen.getByRole('table', { name: 'Failed jobs, newest first' })).toBeTruthy();
    });

    it('explains an application that keeps no failed jobs, and a table it couldn’t read', () => {
        const discarded = failedJobs();

        discarded.page = { state: 'unsupported', reason: "the application doesn't keep failed jobs: `config.queue.failed` is `FailedJobs::Discard`" };
        renderPage('FailedJobs/Index', FailedJobsIndex, { table: failedJobsTable(), pollSeconds: 0, jobs: { state: 'ok', value: discarded } }, '/spinto/failed-jobs');
        expect(screen.getByText('Spinto can’t list failed jobs here')).toBeTruthy();
        expect(screen.getByText('FailedJobs::Discard').tagName).toBe('CODE');
        cleanup();

        renderPage('FailedJobs/Index', FailedJobsIndex, { table: failedJobsTable(), pollSeconds: 0, jobs: readError }, '/spinto/failed-jobs');
        expect(screen.getByText(readError.error.title)).toBeTruthy();
    });
});

describe('a failed job', () => {
    it('shows its error, its redacted payload, its context names and the exact commands, with no working button', () => {
        const job = failedJobs().page;

        if (job.state !== 'value') throw new Error('the fixture has a page');
        renderPage('FailedJobs/Show', FailedJobShow, { id: '1', job: { state: 'ok', value: job.value.items[0]! } }, '/spinto/failed-jobs/1');

        expect(screen.getByRole('heading', { level: 1, name: /demo\.import-contacts/ })).toBeTruthy();
        expect(document.body.textContent).toContain('01a23523-c0ce-7e24-a2bb-d1c07e3f8e44');
        expect(screen.getByRole('link', { name: /01a23523/ }).getAttribute('href')).toBe('/spinto/batches/01a23523-c0ce-7cc7-84e0-0bcc8357b92e');
        expect(within(screen.getByRole('list', { name: 'Context names' })).getByText('import')).toBeTruthy();
        expect(document.body.textContent).toContain('contacts-1796187865');
        expect([...document.querySelectorAll('[data-command]')].map((command) => command.getAttribute('data-command'))).toEqual([
            'queue:retry 01a23523-c0ce-7e24-a2bb-d1c07e3f8e44',
            'queue:forget 01a23523-c0ce-7e24-a2bb-d1c07e3f8e44',
        ]);
        expect(
            screen
                .getAllByRole('button')
                .map((button) => button.getAttribute('aria-label') ?? button.textContent ?? '')
                .filter((name) => /retry|forget|delete/i.test(name) && !name.startsWith('Copy')),
        ).toEqual([]);
        expect(document.body.textContent).toContain('failed_jobs');
        expect(screen.getByRole('link', { name: 'Job history' }).getAttribute('href')).toBe(
            `/spinto/jobs/${encodeURIComponent(`${job.value.items[0]!.connection}:01a23523-c0ce-7e24-a2bb-d1c07e3f8e44`)}`,
        );
    });

    it('says the row is gone, or why it couldn’t be read', () => {
        renderPage('FailedJobs/Show', FailedJobShow, { id: '99', job: { state: 'ok', value: null } }, '/spinto/failed-jobs/99');
        expect(screen.getByRole('heading', { level: 1, name: 'Failed job not found' })).toBeTruthy();
        expect(screen.getByRole('link', { name: 'All failed jobs' }).getAttribute('href')).toBe('/spinto/failed-jobs');
        cleanup();

        renderPage('FailedJobs/Show', FailedJobShow, { id: '1', job: readError }, '/spinto/failed-jobs/1');
        expect(screen.getByRole('heading', { level: 1, name: 'Spinto couldn’t read the failed job' })).toBeTruthy();
    });
});

describe('batches', () => {
    it('words progress in the batch’s own counts, never a percentage', () => {
        const { batch } = finished();

        render(<BatchProgress batch={batch} />);

        expect(document.querySelector('[data-progress]')?.textContent).toBe('3 of 4 processed· 1 failed');
        expect(document.body.textContent).not.toContain('%');
    });

    it('lists batches newest first, each linking to its batch', () => {
        renderPage('Batches/Index', BatchesIndex, { table: batchesTable, filters: { cursor: null, perPage: null }, pollSeconds: 0, rows: { state: 'ok', value: batches() } }, '/spinto/batches');

        const table = screen.getByRole('table', { name: 'Batches, newest first' });

        expect(within(table).getByRole('link', { name: 'Import contacts' }).getAttribute('href')).toBe('/spinto/batches/01a23523-c0ce-7cc7-84e0-0bcc8357b92e');
        expect(table.textContent).toContain('Finished');
        expect(table.textContent).toContain('3 of 4 processed');
    });

    it('shows a finished batch’s counts, members, commands and its checks against the runtime', () => {
        renderPage('Batches/Show', BatchShow, { id: finished().batch.id, pollSeconds: 0, detail: { state: 'ok', value: finished() } }, `/spinto/batches/${finished().batch.id}`);

        expect(screen.getByRole('heading', { level: 1, name: 'Import contacts' })).toBeTruthy();
        const counts = screen.getByRole('region', { name: 'Counts' });

        expect(counts.textContent).toContain('Total4');
        expect(counts.textContent).toContain('Failed1');
        const members = screen.getByRole('table', { name: 'Member jobs, in dispatch order' });

        expect(members.querySelectorAll('tbody tr')).toHaveLength(4);
        expect(within(members).getAllByRole('link')[0]!.getAttribute('href')).toBe(`/spinto/jobs/${finished().members[0]!.jobId}`);
        expect([...document.querySelectorAll('[data-command]')].map((command) => command.getAttribute('data-command'))).toEqual([
            'queue:retry-batch 01a23523-c0ce-7cc7-84e0-0bcc8357b92e',
            'queue:prune-batches --hours=24',
        ]);
        expect(document.body.textContent).toContain('Agrees with the runtime');
        expect(document.body.textContent).toContain('Members agree with the counts');
        expect(document.body.textContent).toContain('keeps going');
    });

    it('shows an unfinished batch as in progress, with no finish time yet', () => {
        renderPage('Batches/Show', BatchShow, { id: inProgress().batch.id, pollSeconds: 0, detail: { state: 'ok', value: inProgress() } }, `/spinto/batches/${inProgress().batch.id}`);

        const heading = screen.getByRole('heading', { level: 1, name: 'Import contacts' });

        expect(heading.parentElement?.textContent).toContain('In progress');
        expect(document.querySelector('[data-batch]')?.textContent).toContain('not yet');
        expect([...document.querySelectorAll('[data-command]')].map((command) => command.getAttribute('data-command'))).toEqual(['queue:retry-batch 01a23523-c0ce-7cc7-84e0-0bcc8357b92e']);
    });

    it('says a batch is gone, or why it couldn’t be read', () => {
        renderPage('Batches/Show', BatchShow, { id: 'nope', pollSeconds: 0, detail: { state: 'ok', value: null } }, '/spinto/batches/nope');
        expect(screen.getByRole('heading', { level: 1, name: 'Batch not found' })).toBeTruthy();
        expect(screen.getByRole('link', { name: 'All batches' }).getAttribute('href')).toBe('/spinto/batches');
        cleanup();

        renderPage('Batches/Show', BatchShow, { id: 'x', pollSeconds: 0, detail: readError }, '/spinto/batches/x');
        expect(screen.getByRole('heading', { level: 1, name: 'Spinto couldn’t read the batch' })).toBeTruthy();
    });
});
