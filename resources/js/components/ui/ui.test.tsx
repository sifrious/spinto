import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { formatDuration, formatRelative, KnownValue, labelFor, shorten, StatusBadge, toneFor } from '.';

describe('formatDuration', () => {
    it.each([
        [450, '450ms'],
        [1_200, '1.2s'],
        [18_000, '18.0s'],
        [123_000, '2m 03s'],
        [(3 * 24 + 4) * 3_600_000, '3d 4h'],
    ])('formats %i ms as %s', (ms, expected) => {
        expect(formatDuration(ms)).toBe(expected);
    });
});

describe('formatRelative', () => {
    it('tells past from future', () => {
        const now = Date.parse('2026-12-01T12:00:00Z');

        expect(formatRelative(now - 120_000, now)).toBe('2 minutes ago');
        expect(formatRelative(now + 240_000, now)).toBe('in 4 minutes');
    });
});

describe('shorten', () => {
    it('keeps the start and the end of a UUID, which differ between runs started together', () => {
        expect(shorten('019ad2f4-7c1e-7b3a-9f10-4c2d8e6a1b07')).toBe('019ad2f4…1b07');
        expect(shorten('short-id')).toBe('short-id');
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
});

describe('StatusBadge', () => {
    it('always shows the word, and the activity of a waiting run', () => {
        render(<StatusBadge status="waiting" activity="sleeping" />);

        expect(screen.getByText('Sleeping')).toBeTruthy();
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
