import { describe, expect, it } from 'vitest';
import { directionForKey, entryUrl, graphNeighbour, isEntryId, keyOrigin, listNeighbour } from './selection';
import { completedRun, waitingRun } from './testing/fixtures';

describe('graphNeighbour', () => {
    const graph = completedRun().graph;

    it('steps through columns with left and right', () => {
        expect(graphNeighbour(graph, 'run:start', 'right')).toBe('step:validate customer');
        expect(graphNeighbour(graph, 'step:validate customer', 'left')).toBe('run:start');
        expect(graphNeighbour(graph, 'step:create account', 'right')).toBe('step:create billing profile');
    });

    it('keeps the lane when moving out of a parallel column, falling back to the nearest', () => {
        expect(graphNeighbour(graph, 'step:reserve subdomain', 'right')).toBe('wait:customers.3.approval');
        expect(graphNeighbour(graph, 'step:reserve subdomain', 'left')).toBe('step:create account');
    });

    it('moves between overlapping entries with up and down', () => {
        expect(graphNeighbour(graph, 'step:create billing profile', 'down')).toBe('step:reserve subdomain');
        expect(graphNeighbour(graph, 'step:reserve subdomain', 'up')).toBe('step:create billing profile');
        expect(graphNeighbour(graph, 'step:create account', 'down')).toBe('step:create account');
    });

    it('stops at the ends', () => {
        expect(graphNeighbour(graph, 'run:start', 'left')).toBe('run:start');
        expect(graphNeighbour(graph, 'run:end', 'right')).toBe('run:end');
    });

    it('jumps to the first and last node', () => {
        expect(graphNeighbour(graph, 'step:create account', 'first')).toBe('run:start');
        expect(graphNeighbour(graph, 'step:create account', 'last')).toBe('run:end');
    });

    it('starts from the first node when nothing is focused', () => {
        expect(graphNeighbour(graph, null, 'right')).toBe('run:start');
    });

    it('reaches the frontier of an unfinished run', () => {
        expect(graphNeighbour(waitingRun().graph, 'wait:customers.1.approval', 'right')).toBe('run:frontier');
    });
});

describe('listNeighbour', () => {
    const ids = ['a', 'b', 'c'];

    it('moves through the list and stops at the ends', () => {
        expect(listNeighbour(ids, 'a', 'down')).toBe('b');
        expect(listNeighbour(ids, 'c', 'down')).toBe('c');
        expect(listNeighbour(ids, 'b', 'up')).toBe('a');
        expect(listNeighbour(ids, 'a', 'up')).toBe('a');
        expect(listNeighbour(ids, 'b', 'last')).toBe('c');
        expect(listNeighbour(ids, null, 'down')).toBe('a');
        expect(listNeighbour([], null, 'down')).toBeNull();
    });
});

describe('keys', () => {
    it('maps arrow keys, Home and End', () => {
        expect(directionForKey('ArrowLeft')).toBe('left');
        expect(directionForKey('ArrowDown')).toBe('down');
        expect(directionForKey('Home')).toBe('first');
        expect(directionForKey('Enter')).toBeNull();
    });
});

describe('entryUrl', () => {
    it('adds the entry, readable in the address bar', () => {
        expect(entryUrl('/spinto/runs/01a2', 'step:charge card')).toBe('/spinto/runs/01a2?entry=step:charge%20card');
    });

    it('replaces an existing entry and keeps other parameters', () => {
        expect(entryUrl('/spinto/runs/01a2?tab=x&entry=step:old#top', 'wait:customers.3.approval')).toBe(
            '/spinto/runs/01a2?tab=x&entry=wait:customers.3.approval#top',
        );
    });

    it('removes the entry when the selection clears', () => {
        expect(entryUrl('/spinto/runs/01a2?entry=step:old', null)).toBe('/spinto/runs/01a2');
    });

    it('escapes characters that would break the query string', () => {
        expect(entryUrl('/r', 'inbox:token #2&x=1')).toBe('/r?entry=inbox:token%20%232%26x%3D1');
    });

    it('keeps an absolute URL absolute', () => {
        expect(entryUrl('http://127.0.0.1:8103/spinto/runs/01a2', 'run:end')).toBe('http://127.0.0.1:8103/spinto/runs/01a2?entry=run:end');
    });

    it('tells entries from the run markers', () => {
        expect(isEntryId('step:charge card')).toBe(true);
        expect(isEntryId('run:frontier')).toBe(false);
        expect(isEntryId(null)).toBe(false);
    });
});

describe('keyOrigin', () => {
    it('names the item whose element received the key', () => {
        const a = {};
        const b = {};
        const elements = new Map([
            ['step:a', a],
            ['step:b', b],
        ]);

        expect(keyOrigin(elements, b)).toBe('step:b');
        expect(keyOrigin(elements, {})).toBeNull();
    });
});
