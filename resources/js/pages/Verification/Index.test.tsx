import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { results } from '../../components/verification/testing';
import { readError } from '../../test/fixtures';
import { renderPage } from '../../test/render';
import VerificationIndex from './Index';

describe('the verification page', () => {
    it('checks each behavior on the latest finished runs, says the window, and links every result to its run', () => {
        const workflows = results();

        renderPage('Verification/Index', VerificationIndex, { window: 25, workflows: { state: 'ok', value: workflows } }, '/spinto/verification');

        expect(document.body.textContent).toContain('the last 25 finished runs per workflow: completed, failed or cancelled, newest first');
        expect(document.body.textContent).toContain('stores nothing');

        const section = screen.getByRole('region', { name: 'customers.onboard' });
        const table = within(section).getByRole('table');
        const rows = within(table).getAllByRole('row').slice(1);
        const first = workflows[0]!.runs[0]!;

        expect(within(table).getAllByRole('columnheader').map((header) => header.textContent)).toEqual(['Run', 'Finished', ...workflows[0]!.behaviors]);
        expect(rows).toHaveLength(workflows[0]!.runs.length);

        const links = rows[0]!.querySelectorAll('[data-result]');

        expect([...links].map((link) => link.getAttribute('data-result'))).toEqual(first.checks.map((check) => check.outcome));
        expect([...links].every((link) => link.getAttribute('href') === `/spinto/runs/${first.run.id}`)).toBe(true);
        expect(links[0]!.getAttribute('title')).toBe(first.checks[0]!.detail);
        expect(within(section).getAllByRole('listitem').length).toBeGreaterThanOrEqual(workflows[0]!.behaviors.length);
    });

    it('shows a run with no result for a behavior as not checked, never as passed (R42)', () => {
        const workflows = results();
        const [first, ...rest] = workflows[0]!.runs;
        const unchecked = { ...first!, checks: first!.checks.slice(0, 1) };

        renderPage('Verification/Index', VerificationIndex, { window: 25, workflows: { state: 'ok', value: [{ ...workflows[0]!, runs: [unchecked, ...rest] }] } }, '/spinto/verification');

        const row = screen.getAllByRole('row').find((candidate) => candidate.getAttribute('data-run') === unchecked.run.id)!;

        expect(row.querySelectorAll('[data-result]')).toHaveLength(1);
        expect(row.textContent).toContain('not checked');
    });

    it('doesn’t poll: it has no live connection status', () => {
        renderPage('Verification/Index', VerificationIndex, { window: 25, workflows: { state: 'ok', value: results() } }, '/spinto/verification');

        expect(screen.queryByText(/Live|Updated/)).toBeNull();
    });

    it('says how to declare a behavior when none is declared, and why it couldn’t read the runs', () => {
        const { unmount } = renderPage('Verification/Index', VerificationIndex, { window: 25, workflows: { state: 'ok', value: [] } }, '/spinto/verification');

        expect(screen.getByText('No expected behaviors declared')).toBeTruthy();
        expect(document.body.textContent).toContain('Spinto::new().expect(…)');
        unmount();

        renderPage('Verification/Index', VerificationIndex, { window: 25, workflows: readError }, '/spinto/verification');
        expect(screen.getAllByText(readError.error.title).length).toBeGreaterThan(0);
    });

    it('says a workflow has no finished run yet', () => {
        renderPage(
            'Verification/Index',
            VerificationIndex,
            { window: 25, workflows: { state: 'ok', value: [{ ...results()[0]!, runs: [] }] } },
            '/spinto/verification',
        );

        expect(document.body.textContent).toContain('No run of this workflow has finished yet');
    });
});
