import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ConnectionStatus, CopyButton, describeKnown, describeStatus, Identifier, KnownValue, knownValue, labelFor, shorten, StatusBadge, StatusWord, toneFor } from '.';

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

    it('warns about a try the worker stopped in the middle of', () => {
        expect(toneFor('interrupted')).toBe('warning');
        expect(labelFor('interrupted')).toBe('Interrupted: the worker stopped mid-try');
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

describe('describeKnown', () => {
    it('keeps each kind of absence distinct', () => {
        const labels = [
            describeKnown({ state: 'none' }).label,
            describeKnown({ state: 'notYet' }).label,
            describeKnown({ state: 'unavailable', reason: 'purged' }).label,
            describeKnown({ state: 'redacted', reason: 'policy' }).label,
            describeKnown({ state: 'unsupported', reason: 'runtime' }).label,
            describeKnown({ state: 'unknown', reason: 'raw value' }).label,
        ];

        expect(new Set(labels).size).toBe(labels.length);
    });

    it('says what the runtime does not record, and why', () => {
        const description = describeKnown({ state: 'unsupported', reason: "The runtime keeps only the last failed try's error." });

        expect(description.label).toBe('not recorded by the runtime');
        expect(description.reason).toBe("The runtime keeps only the last failed try's error.");
    });

    it('carries the reason of a redacted value', () => {
        expect(describeKnown({ state: 'redacted', reason: 'SPINTO_PAYLOADS=hidden' })).toEqual({
            state: 'redacted',
            label: 'redacted',
            reason: 'SPINTO_PAYLOADS=hidden',
        });
    });

    it('lets a caller word an absence for its context', () => {
        expect(describeKnown({ state: 'notYet' }, { notYet: 'still running' }).label).toBe('still running');
        expect(describeKnown({ state: 'none' }, { none: 'no error' }).label).toBe('no error');
    });

    it('has nothing to say about a value', () => {
        expect(describeKnown({ state: 'value', value: null }).label).toBeNull();
    });
});

describe('knownValue', () => {
    it('returns a value, including null, and null for any absence', () => {
        expect(knownValue({ state: 'value', value: null })).toBeNull();
        expect(knownValue({ state: 'value', value: 3 })).toBe(3);
        expect(knownValue({ state: 'none' })).toBeNull();
    });
});

describe('KnownValue with its reason written out', () => {
    it('shows the reason under the absence, in the words given for the place', () => {
        const { container } = render(
            <>
                <KnownValue value={{ state: 'unsupported', reason: 'the runtime keeps one error per step' }} reason="below" />
                <KnownValue value={{ state: 'none' }} labels={{ none: 'no timeout' }} reason="below" />
            </>,
        );

        expect(container.querySelector('[data-known="unsupported"]')?.textContent).toBe('not recorded by the runtimethe runtime keeps one error per step');
        expect(container.querySelector('[data-known="none"]')?.textContent).toBe('no timeout');
        expect(container.querySelector('button')).toBeNull();
    });
});

describe('Identifier', () => {
    it('shows a whole value when asked, selectable with one click, with a button that copies it', () => {
        render(<Identifier value="01a234e7-54c4-7cff-a642-8db30aea053d" label="run ID" full />);

        expect(screen.getByText('01a234e7-54c4-7cff-a642-8db30aea053d').className).toBe('select-all');
        expect(screen.getByRole('button', { name: 'Copy run ID' })).toBeTruthy();
    });
});

describe('CopyButton', () => {
    const clipboard = Object.getOwnPropertyDescriptor(navigator, 'clipboard');
    const execCommand = document.execCommand;

    const browser = (writeText: () => Promise<void>, copied: boolean) => {
        Object.defineProperty(navigator, 'clipboard', { value: { writeText: vi.fn(writeText) }, configurable: true });
        Object.defineProperty(window, 'isSecureContext', { value: true, configurable: true });
        document.execCommand = vi.fn(() => copied);
    };

    afterEach(() => {
        if (clipboard) Object.defineProperty(navigator, 'clipboard', clipboard);
        document.execCommand = execCommand;
    });

    it('copies the value and says so', async () => {
        browser(async () => {}, false);
        render(<CopyButton value="customers.3.approval" label="Copy the token" />);

        fireEvent.click(screen.getByRole('button', { name: 'Copy the token' }));

        await waitFor(() => expect(screen.getByRole('status').textContent).toBe('Copied'));
        expect(navigator.clipboard.writeText).toHaveBeenCalledWith('customers.3.approval');
    });

    it('falls back to a selected textarea where the Clipboard API is refused', async () => {
        browser(async () => Promise.reject(new Error('denied')), true);
        render(<CopyButton value="customers.3.approval" label="Copy the token" />);

        fireEvent.click(screen.getByRole('button', { name: 'Copy the token' }));

        await waitFor(() => expect(screen.getByRole('status').textContent).toBe('Copied'));
        expect(document.execCommand).toHaveBeenCalledWith('copy');
        expect(document.querySelector('textarea')).toBeNull();
    });

    it('never says it copied when the browser refused both ways', async () => {
        browser(async () => Promise.reject(new Error('denied')), false);
        render(<CopyButton value="customers.3.approval" label="Copy the token" />);

        fireEvent.click(screen.getByRole('button', { name: 'Copy the token' }));

        await waitFor(() => expect(document.execCommand).toHaveBeenCalledWith('copy'));
        expect(screen.getByRole('status').textContent).toBe('');
    });
});

describe('ConnectionStatus', () => {
    const at = Date.parse('2026-12-01T11:58:00Z');

    it('says a page is live, and when it last read the store', () => {
        render(<ConnectionStatus state="fresh" updatedAt={at} intervalSeconds={5} />);

        expect(screen.getByRole('status').textContent).toBe('Live');
        expect(document.querySelector('[data-connection="fresh"]')?.textContent).toContain('updated 2 minutes ago');
    });

    it('calls a page that never re-reads a snapshot', () => {
        render(<ConnectionStatus state="fresh" updatedAt={at} intervalSeconds={0} />);

        expect(screen.getByRole('status').textContent).toBe('Snapshot');
    });

    it('says why a stale page is stale, when it tries again, and offers to try now', () => {
        const retry = vi.fn();

        render(<ConnectionStatus state="stale" updatedAt={at} intervalSeconds={5} reason="The server could not be reached." retryAt={Date.parse('2026-12-01T12:00:20Z')} onRetry={retry} />);

        expect(screen.getByRole('status').textContent).toBe('Stale');
        expect(document.body.textContent).toContain('The last refresh failed. The server could not be reached. Spinto tries again in 20 seconds.');

        fireEvent.click(screen.getByRole('button', { name: 'Retry now' }));

        expect(retry).toHaveBeenCalledOnce();
    });

    it('tells a paused, ended, pruned or refused page apart', () => {
        const { rerender } = render(<ConnectionStatus state="paused" updatedAt={at} intervalSeconds={5} />);

        expect(screen.getByRole('status').textContent).toBe('Paused');

        rerender(<ConnectionStatus state="final" updatedAt={at} intervalSeconds={5} />);
        expect(screen.getByRole('status').textContent).toBe('Final');

        rerender(<ConnectionStatus state="gone" updatedAt={at} intervalSeconds={5} />);
        expect(screen.getByRole('status').textContent).toBe('Gone from the store');

        rerender(<ConnectionStatus state="refused" updatedAt={at} intervalSeconds={5} reason="The server answered 419." />);
        expect(screen.getByRole('status').textContent).toBe('Refresh refused');
        expect(document.body.textContent).toContain('The server refused the refresh. The server answered 419. Reload the page to sign in again.');
        expect(screen.queryByRole('button', { name: 'Retry now' })).toBeNull();
    });
});
