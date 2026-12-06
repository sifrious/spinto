import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import JobShow from '../../pages/Jobs/Show';
import { renderPage } from '../../test/render';
import { attempt, coarse, observed } from '../traces/testing';
import { jobHref } from './links';

describe('a job’s history', () => {
    it('links by `connection:job_id`, or by a bare job ID the page looks up', () => {
        expect(jobHref('/spinto', 'database:01a2353c')).toBe('/spinto/jobs/database%3A01a2353c');
        expect(jobHref('/spinto', '01a2353c')).toBe('/spinto/jobs/01a2353c');
    });

    it('lists every attempt the observer recorded, and the runs the job advanced', () => {
        const history = observed.job();

        renderPage('Jobs/Show', JobShow, { job: history.job, pollSeconds: 0, history: { state: 'ok', value: history } }, `/spinto/jobs/${encodeURIComponent(history.job)}`);

        expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('laravel.workflow.advance.v1');

        const attempts = screen.getByRole('list', { name: 'Attempts, first to last' });

        expect(within(attempts).getAllByRole('listitem')).toHaveLength(history.attempts.length);
        expect(attempts.querySelector('[data-attempt="1"]')?.textContent).toContain('outcome not observed');

        const runs = screen.getByRole('list', { name: 'Runs the job advanced' });

        expect(within(runs).getAllByRole('link')[0]!.getAttribute('href')).toBe(`/spinto/runs/${history.runs[0]!.runId}`);
        expect(within(document.querySelector<HTMLElement>('[data-job]')!).getByRole('link', { name: 'Traces' }).getAttribute('href')).toBe('/spinto/traces');
    });

    it('shows both attempts of a retried job that share a number, and says why they do', () => {
        const history = { ...observed.job(), attempts: [attempt(1, { outcome: { state: 'value', value: 'failed' } }), attempt(1)] };

        renderPage('Jobs/Show', JobShow, { job: history.job, pollSeconds: 0, history: { state: 'ok', value: history } }, `/spinto/jobs/${encodeURIComponent(history.job)}`);

        expect(document.querySelectorAll('[data-attempt="1"]')).toHaveLength(2);
        expect(document.body.textContent).toContain('The numbers repeat because the job was put back on its queue');
    });

    it('says when the error a job failed for good with isn’t known, instead of showing none', () => {
        const unknown = attempt(1, { outcome: { state: 'value', value: 'failed' }, error: { state: 'unknown', reason: 'Spinto has no observation of the error' } });
        const history = { ...observed.job(), attempts: [unknown], bounds: [{ ...coarse, id: 'observations', label: 'Observations', reason: 'Older ones weren’t read.' }] };

        renderPage('Jobs/Show', JobShow, { job: history.job, pollSeconds: 0, history: { state: 'ok', value: history } }, `/spinto/jobs/${encodeURIComponent(history.job)}`);

        expect(document.querySelector('[data-attempt="1"]')?.textContent).toContain('error not observed');
        expect(document.querySelector('[data-bound="observations"]')?.textContent).toBe('Observations: Older ones weren’t read.');
    });

    it('says when Spinto observed nothing of the job, and why that can be', () => {
        renderPage('Jobs/Show', JobShow, { job: '42', pollSeconds: 0, history: { state: 'ok', value: null } }, '/spinto/jobs/42');

        expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('No attempts observed for this job');
        expect(document.body.textContent).toContain('never sees jobs that ran on a worker without it');
    });

    it('says why the history couldn’t be read', () => {
        renderPage(
            'Jobs/Show',
            JobShow,
            { job: '42', pollSeconds: 0, history: { state: 'error', error: { kind: 'storeError', title: 'Spinto couldn’t read the job’s history', hint: 'Run migrate.', missing: [] } } },
            '/spinto/jobs/42',
        );

        expect(screen.getAllByText('Spinto couldn’t read the job’s history').length).toBeGreaterThan(0);
    });
});
