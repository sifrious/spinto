import { describe, expect, it } from 'vitest';
import { runsTable } from '../../test/fixtures';
import { around, readTrail } from './CursorPagination';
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
        expect(readTrail('/spinto/runs?status=failed')).toEqual({ cursor: null, trail: [], page: 1 });
    });

    it('ignores a trail without a cursor', () => {
        expect(readTrail('/spinto/runs?trail=a,b')).toEqual({ cursor: null, trail: [], page: 1 });
    });

    it('reads the cursors it came through', () => {
        expect(readTrail('/spinto/runs?cursor=c&trail=a,b')).toEqual({ cursor: 'c', trail: ['a', 'b'], page: 4 });
    });

    it('goes 200 pages back and 20 forward in a URL that stays short', () => {
        const cursor = (page: number) => `v1.${String(page).padStart(108, '0')}`;
        const urls = ['/spinto/traces?queue=mail'];
        for (let page = 2; page <= 200; page++) urls.push(around(urls.at(-1)!, cursor(page)).older!);

        expect(Math.max(...urls.map((url) => url.length))).toBeLessThan(2500);
        expect(urls.map((url) => readTrail(url).page)).toEqual(urls.map((_, index) => index + 1));
        expect(around(urls[2]!, null).newer).toBe(urls[1]);
        expect(around(urls[1]!, null).newer).toBe(urls[0]);

        let url = urls[199]!;
        for (let page = 199; page >= 180; page--) {
            url = around(url, null).newer!;
            expect(readTrail(url)).toMatchObject({ cursor: cursor(page), page });
        }
        expect(around(url, null).newer).toBeNull();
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
