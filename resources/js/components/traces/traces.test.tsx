import { render, screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { AttemptWaterfall } from './AttemptWaterfall';
import { TraceLinkView } from './TraceLink';
import { advance, attempt, readAt, run, tree, untraced } from './testing';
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
    it('reads in order as nested lists, links a try to its entry, and says tracing isn’t configured', () => {
        render(<AttemptWaterfall tree={tree()} readAt={readAt} entryHref={(entry) => `/spinto/runs/${run}?entry=${encodeURIComponent(entry)}`} />);

        const jobs = screen.getByRole('list', { name: 'Job attempts, with the advances and step tries inside them' });
        const advances = within(jobs).getByRole('list', { name: 'Advances in job attempt 1' });
        const tries = within(advances).getByRole('list', { name: 'Step tries in this advance' });

        expect(within(tries).getByRole('link', { name: 'charge card' }).getAttribute('href')).toBe(`/spinto/runs/${run}?entry=step%3Acharge%20card`);
        expect(document.querySelector('[data-tracing="off"]')?.textContent).toContain('SPINTO_TRACE_URL');
        expect(document.querySelectorAll('[data-row]')).toHaveLength(3);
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
