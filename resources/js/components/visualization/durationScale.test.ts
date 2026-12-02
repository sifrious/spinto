import { describe, expect, it } from 'vitest';
import { MIN_WIDTH_PERCENT, placeSegment } from './durationScale';

const span = { start: '2026-12-02T03:00:00Z', end: '2026-12-02T03:01:40Z' };

describe('placeSegment', () => {
    it('places a segment by its real start and end', () => {
        const segment = placeSegment(span, '2026-12-02T03:00:10Z', '2026-12-02T03:00:40Z');

        expect(segment.left).toBeCloseTo(10);
        expect(segment.width).toBeCloseTo(30);
        expect(segment.overflows).toBe(false);
    });

    it('keeps a very short segment visible', () => {
        const segment = placeSegment(span, '2026-12-02T03:00:10Z', '2026-12-02T03:00:10.003Z');

        expect(segment.width).toBeCloseTo(MIN_WIDTH_PERCENT);
    });

    it('clamps a scheduled time past the span and says so', () => {
        const segment = placeSegment(span, '2026-12-02T03:01:00Z', '2026-12-09T03:00:00Z');

        expect(segment.left).toBeCloseTo(60);
        expect(segment.width).toBeCloseTo(40);
        expect(segment.overflows).toBe(true);
    });

    it('keeps a minimum-width segment at the end inside the bar', () => {
        const segment = placeSegment(span, '2026-12-02T03:01:40Z', '2026-12-02T03:01:40Z');

        expect(segment.left + segment.width).toBeLessThanOrEqual(100);
    });

    it('survives a zero-length span', () => {
        const segment = placeSegment({ start: span.start, end: span.start }, span.start, span.start);

        expect(Number.isFinite(segment.left)).toBe(true);
    });
});
