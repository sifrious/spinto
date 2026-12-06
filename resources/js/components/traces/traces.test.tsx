import { fireEvent, render, screen, within } from '@testing-library/react';
import observedTree from '../../../../tests/fixtures/observations.attempt-tree.json';
import { describe, expect, it } from 'vitest';
import TracesIndex from '../../pages/Traces/Index';
import { renderPage } from '../../test/render';
import { AttemptWaterfall } from './AttemptWaterfall';
import { TracingCallout, type TracingStatus } from './JobAttempts';
import { TraceLinkView } from './TraceLink';
import { advance, attempt, attemptsTable, coarse, observed, readAt, tree, untraced } from './testing';
import type { AttemptTree } from './types';
import { hasTraces, waterfall } from './waterfall';

describe('the waterfall rows', () => {
    it('nests each job attempt’s advances and step tries on one span, starting a job attempt at its end minus its duration', () => {
        const { span, rows } = waterfall(tree(), readAt);

        expect(rows.map((row) => [row.depth, row.kind, row.title, row.subtitle, row.status])).toEqual([
            [0, 'job', 'laravel.workflow.advance.v1', 'job attempt 1', 'succeeded'],
            [1, 'advance', 'customers.onboard', 'advance', 'completed'],
            [2, 'try', 'charge card', 'try 1', 'succeeded'],
        ]);
        expect(rows[0]).toMatchObject({ from: '2026-12-02T10:00:00.000Z', to: '2026-12-02T10:00:10Z', durationMs: 10_000 });
        expect(span).toEqual({ start: '2026-12-02T10:00:00.000Z', end: '2026-12-02T10:00:10.000Z' });
    });

    it('runs an unfinished try to the read time, and draws no bar for an attempt it never observed', () => {
        const running = advance({
            outcome: { state: 'notYet' },
            finishedAt: { state: 'notYet' },
            durationMs: { state: 'notYet' },
            tries: [{ ...advance().tries[0]!, outcome: { state: 'notYet' }, finishedAt: { state: 'notYet' }, durationMs: { state: 'notYet' } }],
        });
        const { rows } = waterfall(
            tree({
                jobAttempts: [
                    { attempt: { state: 'unknown', reason: 'Spinto has no observation of this attempt.' }, advances: [] },
                    { attempt: { state: 'value', value: attempt(2, { outcome: { state: 'notYet' }, finishedAt: { state: 'notYet' }, durationMs: { state: 'notYet' } }) }, advances: [running] },
                ],
            }),
            readAt,
        );

        expect(rows[0]).toMatchObject({ subtitle: 'not observed', from: null, missing: 'Spinto has no observation of this attempt.' });
        expect(rows[1]).toMatchObject({ status: 'running', from: null });
        expect(rows[3]).toMatchObject({ kind: 'try', status: 'running', open: true, to: readAt, durationMs: 29_000 });
    });

    it('knows whether any job attempt carries a trace', () => {
        expect(hasTraces(tree())).toBe(false);

        const traced = tree();

        traced.jobAttempts[0]!.attempt = { state: 'value', value: attempt(1, { trace: { state: 'value', value: { traceId: '4bf92f3577b34da6a3ce929d0e0e4736', url: { state: 'unsupported', reason: 'no viewer' } } } }) };
        expect(hasTraces(traced)).toBe(true);
    });
});

describe('the attempt waterfall', () => {
    it('reads in order as nested lists, selects a try’s entry, links a job attempt to its history, and says tracing isn’t configured', () => {
        const selected: string[] = [];
        const { rerender } = render(<AttemptWaterfall tree={tree()} readAt={readAt} onSelect={(entry) => selected.push(entry)} jobHref={(job) => `/spinto/jobs/${encodeURIComponent(job)}`} />);

        const jobs = screen.getByRole('list', { name: 'Job attempts, with the advances and step tries inside them' });
        const advances = within(jobs).getByRole('list', { name: 'Advances in job attempt 1' });
        const tries = within(advances).getByRole('list', { name: 'Step tries in this advance' });
        const step = within(tries).getByRole('button', { name: /^charge card ?, try 1$/ });

        expect(step.getAttribute('aria-pressed')).toBe('false');
        fireEvent.click(step);
        expect(selected).toEqual(['step:charge card']);
        expect(within(jobs).getByRole('link', { name: 'laravel.workflow.advance.v1' }).getAttribute('href')).toBe('/spinto/jobs/database%3A42');
        expect(document.querySelector('[data-tracing="off"]')?.textContent).toContain('SPINTO_TRACE_URL');
        expect(document.querySelectorAll('[data-row]')).toHaveLength(3);

        rerender(<AttemptWaterfall tree={tree()} readAt={readAt} selected="step:charge card" onSelect={() => {}} />);
        expect(screen.getByRole('button', { name: /^charge card ?, try 1$/ }).getAttribute('aria-pressed')).toBe('true');
        expect(document.querySelector('[data-selected]')?.getAttribute('data-row')).toBe('try');
    });

    it('draws a run’s real attempt tree, as the observer recorded it', () => {
        const real = observedTree as AttemptTree;

        render(<AttemptWaterfall tree={real} readAt={real.provenance.readAt} onSelect={() => {}} />);

        expect(document.querySelectorAll('[data-row="job"]')).toHaveLength(real.jobAttempts.length);
        expect(screen.getAllByRole('button', { name: /^provision workspace ?, try \d$/ }).length).toBeGreaterThan(1);
        expect(document.querySelector('[data-tracing="off"]')).not.toBeNull();
    });

    it('explains a try its worker cut short, which the runtime doesn’t count', () => {
        const cut = advance({ tries: [{ ...advance().tries[0]!, outcome: { state: 'value', value: 'interrupted' }, finishedAt: { state: 'value', value: '2026-12-02T10:00:02Z' } }] });

        render(<AttemptWaterfall tree={tree({ jobAttempts: [{ attempt: { state: 'value', value: attempt(1) }, advances: [cut] }] })} readAt={readAt} />);

        expect(document.querySelector('[data-row="try"]')?.getAttribute('data-status')).toBe('interrupted');
        expect(document.querySelector('[data-interrupted]')?.textContent).toContain('The runtime doesn’t count such a try');
    });

    it('lists the gaps in what Spinto observed, and says when it observed nothing', () => {
        const { unmount } = render(<AttemptWaterfall tree={tree({ gaps: ['Two tries ran before Spinto was installed.'] })} readAt={readAt} />);

        expect(document.querySelector('[data-gaps]')?.textContent).toContain('Two tries ran before Spinto was installed.');
        unmount();

        render(<AttemptWaterfall tree={tree({ jobAttempts: [] })} readAt={readAt} />);
        expect(screen.getByText('No job attempts observed for this run')).toBeTruthy();
    });
});

describe('a trace link', () => {
    it('links to the trace viewer in a new tab, and refuses a link that isn’t a web address', () => {
        const { rerender } = render(
            <TraceLinkView trace={{ state: 'value', value: { traceId: '4bf92f3577b34da6a3ce929d0e0e4736', url: { state: 'value', value: 'https://traces.example.com/trace/4bf92f3577b34da6a3ce929d0e0e4736' } } }} />,
        );
        const link = screen.getByRole('link', { name: /Open trace/ });

        expect(link.getAttribute('href')).toBe('https://traces.example.com/trace/4bf92f3577b34da6a3ce929d0e0e4736');
        expect(link.getAttribute('rel')).toBe('noopener noreferrer');

        rerender(<TraceLinkView trace={{ state: 'value', value: { traceId: 'abc', url: { state: 'value', value: 'javascript:alert(1)' } } }} />);
        expect(screen.queryByRole('link', { name: /Open trace/ })).toBeNull();
        expect(document.body.textContent).toContain('isn’t a web address');

        rerender(<TraceLinkView trace={{ state: 'value', value: { traceId: 'abc', url: { state: 'unsupported', reason: 'SPINTO_TRACE_URL isn’t set' } } }} />);
        expect(document.body.textContent).toContain('no trace viewer configured');

        rerender(<TraceLinkView trace={untraced} />);
        expect(document.body.textContent).toContain('tracing isn’t configured');
    });
});

describe('the traces page', () => {
    const off: TracingStatus = {
        exporter: { state: 'unsupported', reason: 'tracing isn’t configured: neither OTEL_EXPORTER_OTLP_TRACES_ENDPOINT nor OTEL_EXPORTER_OTLP_ENDPOINT is set' },
        viewer: { state: 'unsupported', reason: 'SPINTO_TRACE_URL isn’t set, so trace IDs show without a link to a trace viewer' },
    };

    it('lists the observed job attempts, each linking to its job’s history, with its outcome and trace', () => {
        renderPage('Traces/Index', TracesIndex, { table: attemptsTable(), pollSeconds: 0, tracing: off, rows: { state: 'ok', value: observed.attempts() } }, '/spinto/traces');

        const attempts = observed.attempts().items;
        const table = screen.getByRole('table', { name: 'Job attempts, newest first' });
        const rows = within(table).getAllByRole('row').slice(1);

        expect(rows).toHaveLength(attempts.length);
        expect(within(rows[0]!).getByRole('link').getAttribute('href')).toBe(`/spinto/jobs/${encodeURIComponent(attempts[0]!.job)}`);
        expect(rows[0]!.textContent).toContain('Succeeded');
        expect(rows[0]!.textContent).toContain('tracing isn’t configured');
    });

    it('says when the jobs to filter by aren’t all of them', () => {
        const names = { ...coarse, id: 'jobNames', label: 'Jobs by name' };
        renderPage('Traces/Index', TracesIndex, { table: attemptsTable(), pollSeconds: 0, tracing: off, filterBounds: [names], rows: { state: 'ok', value: observed.attempts() } }, '/spinto/traces');

        expect(document.querySelector('[data-bound="jobNames"]')).toBeTruthy();
    });

    it('says why there is no next page through a coarser connection, and which setting to change', () => {
        renderPage('Traces/Index', TracesIndex, { table: attemptsTable(), pollSeconds: 0, tracing: off, rows: { state: 'ok', value: { ...observed.attempts(), nextCursor: null, bounds: [coarse] } } }, '/spinto/traces');

        const notice = document.querySelector('[data-bound="jobAttempts"]')!;

        expect(screen.getByText('Not everything was read')).toBeTruthy();
        expect([...notice.querySelectorAll('code')].map((code) => code.textContent)).toEqual(['time_precision', 'DB_TIME_PRECISION']);
        expect(screen.queryByRole('link', { name: 'Older' })).toBeNull();
    });

    it('says tracing isn’t configured, and which piece is missing', () => {
        const { unmount } = render(<TracingCallout tracing={off} />);
        const callout = document.querySelector('[data-tracing="off"]')!;

        expect(callout.textContent).toContain('Tracing isn’t configured');
        expect(callout.textContent).toContain('OTEL_EXPORTER_OTLP_ENDPOINT is set.');
        expect(callout.textContent).toContain('SPINTO_TRACE_URL isn’t set');
        unmount();

        render(<TracingCallout tracing={{ ...off, exporter: { state: 'value', value: 'OTEL_EXPORTER_OTLP_ENDPOINT gives the trace exporter an endpoint.' } }} />);
        expect(document.querySelectorAll('[data-tracing="off"] li')).toHaveLength(1);
    });

    it('says so quietly once both the exporter and the trace viewer are set', () => {
        render(
            <TracingCallout
                tracing={{
                    exporter: { state: 'value', value: 'OTEL_EXPORTER_OTLP_ENDPOINT gives the trace exporter an endpoint.' },
                    viewer: { state: 'value', value: 'SPINTO_TRACE_URL links each trace ID to your trace viewer.' },
                }}
            />,
        );

        expect(document.querySelector('[data-tracing="off"]')).toBeNull();
        expect(document.querySelector('[data-tracing="on"]')?.textContent).toContain('SPINTO_TRACE_URL links each trace ID');
    });
});
