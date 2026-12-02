import { cleanup, render, screen, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { EvidenceCheck } from '../../contracts/spinto';
import RunsShow, { type RunsShowProps } from '../../pages/Runs/Show';
import { checkedRun, completedRun, interruptedRun } from '../workflows/testing/fixtures';
import { behaviorSummary, isExpectation, splitChecks } from './behaviors';

vi.mock('@inertiajs/react', () => ({
    usePage: () => ({ props: { spinto: { path: '/spinto' }, errors: {} } }),
    usePoll: () => ({ start: () => {}, stop: () => {}, polling: false }),
    router: { replace: () => {}, reload: () => {} },
    Head: () => null,
}));

// Without matchMedia the run page lays itself out for a desktop, with the inspector beside the graph.
let matchMedia: typeof window.matchMedia;

beforeEach(() => {
    matchMedia = window.matchMedia;
    // @ts-expect-error removed for the test, restored after it.
    delete window.matchMedia;
});

afterEach(() => {
    cleanup();
    window.matchMedia = matchMedia;
});

const props = (detail: RunsShowProps['detail'], selected: string | null = null): RunsShowProps => ({
    runId: detail?.run.id ?? 'missing',
    detail,
    selected,
    unknownEntry: null,
    missing: null,
    pollMs: 5000,
});

const check = (id: string, outcome: EvidenceCheck['outcome']): EvidenceCheck => ({ id, label: id, outcome, detail: '', source: 'derived' });

describe('expected behaviors', () => {
    it('tells the host’s checks apart from Spinto’s own by their ID', () => {
        const { behaviors, own } = splitChecks(checkedRun().evidence);

        expect(behaviors.map((behavior) => behavior.label)).toEqual(['build welcome pack finishes within 10 s', 'build welcome pack runs exactly once']);
        expect(own.map((own) => own.id)).toEqual(['runtime-agreement', 'schema', 'observations']);
        expect(isExpectation(check('expectation:x', 'pass'))).toBe(true);
        expect(isExpectation(check('schema', 'pass'))).toBe(false);
    });

    it('sums them up worst first, naming them once', () => {
        const checks = [check('expectation:a', 'pass'), check('expectation:b', 'fail'), check('expectation:c', 'blocked'), check('expectation:d', 'pass')];

        expect(behaviorSummary(checks).map((part) => part.label)).toEqual(['1 expected behavior failed', '1 blocked', '2 passed']);
        expect(behaviorSummary(checks, { noun: false }).map((part) => part.label)).toEqual(['1 failed', '1 blocked', '2 passed']);
        expect(behaviorSummary([check('expectation:a', 'pass'), check('expectation:b', 'pass')])[0]!.label).toBe('2 expected behaviors passed');
        expect(behaviorSummary([])).toEqual([]);
    });

    it('keeps a completed run completed while one of its behaviors fails', () => {
        render(<RunsShow {...props(checkedRun())} />);

        const header = document.querySelector('header')!;
        const status = header.querySelector('[data-ui-badge][data-status]')!;

        expect(status.textContent).toBe('Completed');

        const summary = header.querySelector('[data-behavior-summary]')!;

        expect(summary.closest('div')!.querySelector('dt')!.textContent).toBe('Expected behaviors');
        expect(summary.textContent).toContain('1 failed');
        expect(summary.textContent).toContain('1 blocked');
        // The summary is beside the status, not inside its badge.
        expect(status.contains(summary)).toBe(false);
    });

    it('lists each behavior with its outcome, label and detail, apart from Spinto’s own checks', () => {
        render(<RunsShow {...props(checkedRun())} />);

        const inspector = document.querySelector('[data-inspector="run"]') as HTMLElement;
        const behaviors = inspector.querySelector('[data-behaviors]') as HTMLElement;
        const items = within(behaviors).getAllByRole('listitem');

        expect(items).toHaveLength(2);
        expect(items[0]!.dataset.behavior).toBe('fail');
        expect(within(items[0]!).getByText('build welcome pack finishes within 10 s')).toBeTruthy();
        expect(within(items[0]!).getByText('Failed')).toBeTruthy();
        // The detail is shown as the check wrote it.
        expect(items[0]!.textContent).toContain('Expected at most 10 s; observed 20.0 s. Compared step:build welcome pack');
        expect(items[1]!.dataset.behavior).toBe('blocked');
        expect(within(items[1]!).getByText('Blocked')).toBeTruthy();

        const own = inspector.querySelector('[data-checks]') as HTMLElement;

        expect(own.textContent).toContain('Agrees with the runtime');
        expect(own.textContent).not.toContain('welcome pack');
    });

    it('shows the behaviors in an entry’s inspector too', () => {
        render(<RunsShow {...props(checkedRun(), 'step:build welcome pack')} />);

        expect(document.querySelector('[data-inspector="entry"] [data-behaviors]')).toBeTruthy();
    });

    it('adds nothing to a run without declared behaviors', () => {
        render(<RunsShow {...props(completedRun())} />);

        expect(document.querySelector('[data-behavior-summary]')).toBeNull();
        expect(document.querySelector('[data-behaviors]')).toBeNull();
        expect(screen.queryByText('Expected behaviors')).toBeNull();
    });
});

describe('an interrupted try', () => {
    it('is listed with its words, marked as observed by Spinto, apart from the tries the store recorded', () => {
        render(<RunsShow {...props(interruptedRun(), 'step:build welcome pack')} />);

        const attempts = document.querySelector('[data-attempts]') as HTMLElement;
        const [first, second] = [...attempts.querySelectorAll<HTMLElement>('[data-attempt]')];

        expect(first!.dataset.outcome).toBe('interrupted');
        expect(first!.textContent).toContain('Interrupted: the worker stopped mid-try');
        expect(first!.querySelector('[data-observed]')?.textContent).toBe('observed by Spinto');
        expect(first!.textContent).toContain('The runtime doesn’t count such a try');
        expect(second!.dataset.outcome).toBe('succeeded');
        expect(second!.querySelector('[data-observed]')).toBeNull();
        expect(second!.textContent).toContain('from workflow_steps');
        expect(document.body.textContent).toContain('1 interrupted');
        expect(document.body.textContent).toContain("Spinto's own observer, which also sees a try a stopped worker cut short");
    });
});
