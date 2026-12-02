import { describe, expect, it } from 'vitest';
import { describeKnown, valueOf } from './known';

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

describe('valueOf', () => {
    it('returns a value, including null', () => {
        expect(valueOf({ state: 'value', value: null })).toBeNull();
        expect(valueOf({ state: 'value', value: 3 })).toBe(3);
        expect(valueOf({ state: 'none' })).toBeUndefined();
    });
});
