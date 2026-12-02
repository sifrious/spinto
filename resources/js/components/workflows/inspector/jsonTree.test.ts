import { describe, expect, it } from 'vitest';
import { buildTree, containerPointers, escapeToken, initiallyOpen, summary, typeOf } from './jsonTree';

describe('buildTree', () => {
    const input = { customer_id: 3, billing_token: '[redacted]', tags: ['a', 'b'], nested: { 'a/b': null, 'x~y': true } };
    const tree = buildTree(input, ['/billing_token']);

    it('keeps the payload shape with JSON pointers', () => {
        expect(tree.type).toBe('object');
        expect(tree.children.map((child) => child.pointer)).toEqual(['/customer_id', '/billing_token', '/tags', '/nested']);
        expect(tree.children[2]!.children.map((child) => child.pointer)).toEqual(['/tags/0', '/tags/1']);
    });

    it('escapes pointer tokens', () => {
        expect(tree.children[3]!.children.map((child) => child.pointer)).toEqual(['/nested/a~1b', '/nested/x~0y']);
        expect(escapeToken('a~/b')).toBe('a~0~1b');
    });

    it('flags exactly the values the policy replaced', () => {
        const redacted = tree.children.filter((child) => child.redacted).map((child) => child.key);

        expect(redacted).toEqual(['billing_token']);
    });

    it('keeps null as a value of its own', () => {
        const nullValue = tree.children[3]!.children[0]!;

        expect(nullValue.type).toBe('null');
        expect(nullValue.text).toBe('null');
        expect(buildTree(null, []).text).toBe('null');
    });

    it('renders scalars as JSON text', () => {
        expect(buildTree('ws-000003', []).text).toBe('"ws-000003"');
        expect(buildTree(30, []).text).toBe('30');
    });
});

describe('tree helpers', () => {
    it('summarises containers', () => {
        expect(summary(buildTree({ a: 1, b: 2 }, []))).toBe('{2 keys}');
        expect(summary(buildTree([1], []))).toBe('[1 item]');
        expect(summary(buildTree({}, []))).toBe('{}');
        expect(summary(buildTree([], []))).toBe('[]');
    });

    it('lists containers for expand all', () => {
        expect(containerPointers(buildTree({ a: { b: [1] }, c: 1 }, []))).toEqual(['', '/a', '/a/b']);
    });

    it('opens the root and small children first', () => {
        const open = initiallyOpen(buildTree({ Onboarded: { account_id: 'acct' } }, []));

        expect([...open]).toEqual(['', '/Onboarded']);
    });

    it('keeps large children closed', () => {
        const big = Object.fromEntries(Array.from({ length: 50 }, (_, index) => [`k${index}`, index]));
        const open = initiallyOpen(buildTree({ big, small: { a: 1 } }, []), 40);

        expect(open.has('/big')).toBe(false);
        expect(open.has('/small')).toBe(true);
    });

    it('names JSON types', () => {
        expect([typeOf(null), typeOf([]), typeOf({}), typeOf('x'), typeOf(1), typeOf(false)]).toEqual(['null', 'array', 'object', 'string', 'number', 'boolean']);
    });
});
