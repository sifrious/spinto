import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { NavigationItem } from '../contracts/spinto';
import { renderPage } from '../test/render';
import { navigationSections } from './AppShell';

const item = (key: string, group: string | null): NavigationItem => ({ key, label: key, href: `/spinto/${key}`, icon: 'squares-2x2', badge: null, group });

function Blank() {
    return <p>Page</p>;
}

describe('navigation sections', () => {
    it('keeps adjacent items of a group together, in the server’s order', () => {
        const sections = navigationSections([item('a', null), item('b', 'G'), item('c', 'G'), item('d', null), item('e', 'H')]);

        expect(sections.map((section) => [section.group, section.items.map((entry) => entry.key)])).toEqual([
            [null, ['a']],
            ['G', ['b', 'c']],
            [null, ['d']],
            ['H', ['e']],
        ]);
        expect(navigationSections([])).toEqual([]);
    });

    it('lists each group under its heading, as a named group of links', () => {
        renderPage('Blank', Blank, {}, '/spinto/runs/019ad2f4-7c1e-7b3a-9f10-4c2d8e6a1b07');

        const nav = screen.getByRole('navigation', { name: 'Spinto' });
        const workflows = within(nav).getByRole('group', { name: 'Workflows' });

        expect(within(workflows).getAllByRole('link').map((link) => link.textContent)).toEqual(['Runs', 'Failures', 'Waiting', 'Definitions']);
        // A run's page sits under Runs.
        expect(within(workflows).getByRole('link', { name: 'Runs' }).getAttribute('aria-current')).toBe('page');
        expect(within(nav).getByRole('link', { name: 'Overview' }).getAttribute('aria-current')).toBeNull();
        expect(within(nav).getByRole('link', { name: 'Environment' }).closest('[role="group"]')).toBeNull();
        expect(within(within(nav).getByRole('group', { name: 'Queues' })).getAllByRole('link').map((link) => link.textContent)).toEqual([
            'Queues',
            'Failed jobs',
            'Batches',
            'Workers',
        ]);
        expect(within(nav).getByRole('link', { name: 'Verification' }).closest('[role="group"]')).toBeNull();
    });

});
