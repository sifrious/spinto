import { describe, expect, it } from 'vitest';
import { evidenceInUse, evidenceOfKnown, evidenceOfSource } from './evidence';
import { pointAt, prefixOf, route } from './geometry';
import { type Motion, revealInOrder, sample, settled } from './motion';
import { hash, seeded } from './seeded';
import { duplicateIds, unknownEndpoints, unknownTargets } from './validate';

describe('evidence', () => {
    it('classes a record by the source its provenance names', () => {
        expect(evidenceOfSource('workflowStore')).toBe('recorded');
        expect(evidenceOfSource('observation')).toBe('observed');
        expect(evidenceOfSource('derived')).toBe('derived');
        expect(evidenceOfSource('fixture')).toBe('conceptual');
    });

    it('keeps "not yet" apart from "scheduled" and "not recorded"', () => {
        expect(evidenceOfKnown({ state: 'value', value: 1 }, 'workflowStore')).toBe('recorded');
        expect(evidenceOfKnown({ state: 'notYet' }, 'workflowStore')).toBe('unknown');
        expect(evidenceOfKnown({ state: 'notYet' }, 'workflowStore', { scheduled: true })).toBe('scheduled');
        expect(evidenceOfKnown({ state: 'unavailable', reason: 'pruned' }, 'workflowStore')).toBe('notRecorded');
        expect(evidenceOfKnown({ state: 'redacted', reason: 'secret' }, 'workflowStore')).toBe('unknown');
    });

    it('lists only the classes in use, in legend order', () => {
        expect(evidenceInUse(['scheduled', 'recorded', 'recorded'])).toEqual(['recorded', 'scheduled']);
    });
});

describe('seeded', () => {
    it('gives the same sequence for the same seed', () => {
        const a = seeded(hash('run:1'));
        const b = seeded(hash('run:1'));

        expect([a(), a(), a()]).toEqual([b(), b(), b()]);
        expect(hash('run:1')).not.toBe(hash('run:2'));
    });
});

describe('geometry', () => {
    const line = [[0, 0], [10, 0], [10, 10]] as const;

    it('finds the point a fraction along a line by distance', () => {
        expect(pointAt([...line], 0.25)).toEqual([5, 0]);
        expect(pointAt([...line], 0.75)).toEqual([10, 5]);
        expect(pointAt([...line], 1)).toEqual([10, 10]);
    });

    it('cuts a line to its first part', () => {
        expect(prefixOf([...line], 0.5)).toEqual([[0, 0], [10, 0]]);
    });

    it('routes straight between level boxes and with one elbow otherwise', () => {
        expect(route({ x: 0, y: 0, width: 10, height: 10 }, { x: 30, y: 0, width: 10, height: 10 })).toEqual([[10, 5], [30, 5]]);
        expect(route({ x: 0, y: 0, width: 10, height: 10 }, { x: 30, y: 40, width: 10, height: 10 })).toHaveLength(4);
    });
});

describe('motion', () => {
    const motion: Motion = {
        basis: 'conceptual',
        length: 2000,
        loopFrom: 1000,
        cues: [
            { target: 'a', effect: 'reveal', at: 0, duration: 100 },
            { target: 'b', effect: 'reveal', at: 500, duration: 100 },
            { target: 'b', effect: 'emphasise', at: 800, duration: 200 },
            { target: 'link', effect: 'trace', at: 600, duration: 400 },
            { target: 'link', effect: 'pulse', at: 1200, duration: 400 },
        ],
    };

    it('is a pure function of the timestamp', () => {
        expect(sample(motion, 300)('b').visible).toBe(0);
        expect(sample(motion, 700)('b').visible).toBe(1);
        expect(sample(motion, 900)('b').emphasis).toBeCloseTo(1, 5);
        expect(sample(motion, 600)('link').progress).toBe(0);
        expect(sample(motion, 1000)('link').progress).toBe(1);
        expect(sample(motion, 1400)('link').travelling).toBeCloseTo(0.5, 5);
        expect(sample(motion, 300)).not.toBe(sample(motion, 300));
        expect(sample(motion, 300)('b')).toEqual(sample(motion, 300)('b'));
    });

    it('loops back without hiding what was revealed', () => {
        expect(sample(motion, 2300)('b').visible).toBe(1);
        expect(sample(motion, 2400)('link').travelling).toBeCloseTo(0.5, 5);
    });

    it('shows the settled frame under reduced motion and for marks without cues', () => {
        expect(sample(motion, 0, { reducedMotion: true })('b')).toEqual(settled);
        expect(sample(motion, 0)('unmentioned')).toEqual(settled);
        expect(sample(null, 0)('a')).toEqual(settled);
    });

    it('reveals in reading order and traces each link after both ends', () => {
        const order = revealInOrder(['a', 'b'], [{ id: 'a->b', from: 'a', to: 'b' }], { step: 100, duration: 50 });
        const trace = order.cues.find((cue) => cue.target === 'a->b')!;

        expect(trace.at).toBe(200);
        expect(order.basis).toBe('conceptual');
    });
});

describe('validation', () => {
    it('names duplicate ids, unknown ends and unknown cue targets by code and path', () => {
        expect(duplicateIds([{ id: 'a' }, { id: 'a' }], 'nodes')[0]).toMatchObject({ code: 'VIZ_ID_DUPLICATE', path: 'nodes[1].id' });
        expect(unknownEndpoints(new Set(['a']), [{ from: 'a', to: 'b' }], 'edges')[0]).toMatchObject({ code: 'VIZ_LINK_UNKNOWN_END', path: 'edges[0].to' });
        expect(unknownTargets(new Set(['a']), { basis: 'conceptual', length: 1, cues: [{ target: 'z', effect: 'reveal', at: 0, duration: 1 }] })[0]!.code).toBe('VIZ_CUE_UNKNOWN_TARGET');
    });
});
