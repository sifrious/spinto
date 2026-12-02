import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { Command } from '../ui';
import { ActionCommands } from './ActionCommands';

describe('commands', () => {
    it('shows a command whole and copies exactly the command, without the prompt', async () => {
        const writeText = vi.spyOn(navigator.clipboard, 'writeText').mockResolvedValue();
        Object.defineProperty(window, 'isSecureContext', { value: true, configurable: true });

        render(<Command command="queue:retry 9f2c" label="Copy the retry command" />);

        expect(document.querySelector('[data-command]')?.textContent).toBe('$queue:retry 9f2c');
        fireEvent.click(screen.getByRole('button', { name: 'Copy the retry command' }));

        await waitFor(() => expect(writeText).toHaveBeenCalledWith('queue:retry 9f2c'));
    });

    it('lists a record’s actions as the commands to run, with why the dashboard doesn’t run them', () => {
        render(
            <ActionCommands
                actions={[
                    { key: 'retry', label: 'Retry', enabled: false, disabledReason: 'Spinto is read-only in this release.', cliEquivalent: 'queue:retry 9f2c' },
                    { key: 'forget', label: 'Forget', enabled: false, disabledReason: null, cliEquivalent: 'queue:forget 9f2c' },
                    { key: 'inspect', label: 'Inspect', enabled: false, disabledReason: null, cliEquivalent: null },
                ]}
            />,
        );

        const list = screen.getByRole('list', { name: 'Actions, as commands' });

        expect([...list.querySelectorAll('[data-command]')].map((command) => command.getAttribute('data-command'))).toEqual(['queue:retry 9f2c', 'queue:forget 9f2c']);
        expect(screen.getByRole('button', { name: 'Copy the forget command' })).toBeTruthy();
        expect(screen.getByText('Spinto is read-only in this release.')).toBeTruthy();
        expect(screen.getByText('No command does this.')).toBeTruthy();
        // No button runs anything.
        expect(screen.getAllByRole('button').every((button) => /^Copy /.test(button.getAttribute('aria-label') ?? ''))).toBe(true);
    });

    it('draws nothing without actions', () => {
        const { container } = render(<ActionCommands actions={[]} />);

        expect(container.innerHTML).toBe('');
    });
});
