import { describe, expect, it } from 'vitest';
import { runsTable } from '../../test/fixtures';
import { readTrail } from './CursorPagination';
import { rowKeys } from './ResourceTable';
import { describeEmpty } from './emptyState';
import { withQuery } from './query';

describe('describeEmpty', () => {
    it('names every filter that emptied the list', () => {
        const empty = describeEmpty(runsTable({ status: 'failed', workflow: 'customers.onboard', search: '01a2', range: '7d' }), { noun: 'runs', paged: false });

        expect(empty.heading).toBe('No failed runs of customers.onboard matching “01a2” in the last 7 days');
        expect(empty.filtered).toBe(true);
        expect(empty.body).toMatch(/wider time range/);
    });

    it('falls back to the table’s own empty state without filters', () => {
        expect(describeEmpty(runsTable(), { noun: 'runs', paged: false }).heading).toBe('No runs yet');
    });

    it('says when there is nothing older', () => {
        expect(describeEmpty(runsTable(), { noun: 'runs', paged: true }).heading).toBe('No older runs');
    });
});

describe('cursor trail', () => {
    it('starts at the newest page', () => {
        expect(readTrail('/spinto/runs?status=failed')).toEqual({ cursor: null, trail: [] });
    });

    it('ignores a trail without a cursor', () => {
        expect(readTrail('/spinto/runs?trail=a,b')).toEqual({ cursor: null, trail: [] });
    });

    it('reads the cursors it came through', () => {
        expect(readTrail('/spinto/runs?cursor=c&trail=a,b')).toEqual({ cursor: 'c', trail: ['a', 'b'] });
    });
});

describe('withQuery', () => {
    it('sets and removes parameters, keeping the rest', () => {
        expect(withQuery('/spinto/runs?status=failed&cursor=x', { cursor: null, workflow: 'billing' })).toBe('/spinto/runs?status=failed&workflow=billing');
    });
});

describe('row keys', () => {
    it('keeps every row’s key its own when a record is listed more than once', () => {
        const table = { ...runsTable(), recordKey: 'job' };

        expect(rowKeys(table, [{ job: 'database:1' }, { job: 'database:2' }, { job: 'database:1' }, { job: 'database:1' }, {}])).toEqual([
            'database:1',
            'database:2',
            'database:1#1',
            'database:1#2',
            '4',
        ]);
    });
});
