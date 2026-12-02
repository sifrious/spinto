import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { describeStatus, KnownValue, labelFor, shorten, StatusBadge, StatusWord, toneFor } from '.';

describe('shorten', () => {
    it('keeps the start and the end of a UUID, which differ between runs started together', () => {
        expect(shorten('019ad2f4-7c1e-7b3a-9f10-4c2d8e6a1b07')).toBe('019ad2f4…1b07');
        expect(shorten('01a234c7-65e3-7c96-8b40-f1ee6d1bd59e')).toBe('01a234c7…d59e');
        expect(shorten('short-id')).toBe('short-id');
        expect(shorten('run-1')).toBe('run-1');
    });
});

describe('toneFor', () => {
    it('gives a word one tone wherever it appears', () => {
        expect(toneFor('failed')).toBe('danger');
        expect(toneFor('retryScheduled')).toBe('warning');
        expect(toneFor('completed')).toBe('success');
        expect(toneFor('something new')).toBe('neutral');
        expect(labelFor('awaitingResume')).toBe('Awaiting resume');
    });

    it('gives every run and entry status one tone', () => {
        expect(toneFor('running')).toBe('info');
        expect(toneFor('waiting')).toBe('info');
        expect(toneFor('pending')).toBe('neutral');
        expect(toneFor('cancelled')).toBe('neutral');
        expect(toneFor('unrecognized')).toBe('neutral');
        expect(toneFor(null)).toBe('neutral');
    });

    it('warns while a step waits out its backoff, and not while a run awaits a resume', () => {
        expect(toneFor('retryScheduled')).toBe('warning');
        expect(toneFor('awaitingResume')).toBe('info');
        expect(labelFor('retryScheduled')).toBe('Retry scheduled');
    });
});

describe('describeStatus', () => {
    it('shows an unfinished run by its activity, in the activity\'s tone', () => {
        expect(describeStatus({ status: 'waiting', activity: 'retryScheduled' })).toEqual({ shown: 'retryScheduled', tone: 'warning', label: 'Retry scheduled' });
        expect(describeStatus({ status: 'completed', activity: 'finished' })).toEqual({ shown: 'completed', tone: 'success', label: 'Completed' });
    });

    it('shows the raw value of a status it does not recognize', () => {
        expect(describeStatus({ status: 'unrecognized', raw: 'paused' }).label).toBe('paused');
        expect(describeStatus({ status: 'completed', raw: 'completed' }).label).toBe('Completed');
    });
});

describe('StatusBadge', () => {
    it('always shows the word, and the activity of a waiting run', () => {
        render(<StatusBadge status="waiting" activity="sleeping" />);

        expect(screen.getByText('Sleeping')).toBeTruthy();
        expect(document.querySelector('[data-spinto-tone="info"]')?.textContent).toBe('Sleeping (status waiting)');
    });
});

describe('StatusWord', () => {
    it('puts the word beside a dot in its tone, and lets a caller word it for its place', () => {
        render(
            <>
                <StatusWord status="retryScheduled" />
                <StatusWord status="failed" label="Failed, then tried again" />
            </>,
        );

        expect(document.querySelector('[data-status="retryScheduled"]')?.textContent).toBe('Retry scheduled');
        expect(document.querySelector('[data-status="retryScheduled"]')?.className).toContain('text-tone-warning');
        expect(document.querySelector('[data-status="failed"]')?.textContent).toBe('Failed, then tried again');
    });
});

describe('KnownValue', () => {
    it('tells every kind of absence apart', () => {
        const { container } = render(
            <>
                <KnownValue value={{ state: 'value', value: 3 }} />
                <KnownValue value={{ state: 'none' }} />
                <KnownValue value={{ state: 'notYet' }} />
                <KnownValue value={{ state: 'unavailable', reason: 'the run was purged' }} />
                <KnownValue value={{ state: 'redacted', reason: 'payloads are hidden' }} />
                <KnownValue value={{ state: 'unsupported', reason: 'the runtime keeps one error per step' }} />
                <KnownValue value={{ state: 'unknown', reason: 'the entry is unreadable' }} />
            </>,
        );

        expect(container.textContent).toContain('3');
        expect(screen.getByText('—')).toBeTruthy();
        expect(screen.getByText('not yet')).toBeTruthy();
        expect(screen.getByText('unavailable')).toBeTruthy();
        expect(screen.getByText('redacted')).toBeTruthy();
        expect(screen.getByText('not recorded by the runtime')).toBeTruthy();
        expect(screen.getByText('unknown')).toBeTruthy();
    });
});
