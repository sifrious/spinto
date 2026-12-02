import { toMillis } from '../workflows/format';

/**
 * Maps real times onto a bar that spans the run, as percentages. A scheduled time past the end of
 * the span is clamped to the edge and flagged, so a seven-day timeout doesn't flatten everything
 * else into a sliver.
 */

export interface Span {
    start: string;
    end: string;
}

export interface Segment {
    left: number;
    width: number;
    /** The real interval runs past the right edge of the span. */
    overflows: boolean;
}

/** The narrowest a segment draws, so a 3 ms step is still visible. */
export const MIN_WIDTH_PERCENT = 0.6;

export function placeSegment(span: Span, from: string, to: string): Segment {
    const start = toMillis(span.start);
    const total = Math.max(1, toMillis(span.end) - start);
    const a = clamp((toMillis(from) - start) / total);
    const rawEnd = (toMillis(to) - start) / total;
    const b = clamp(rawEnd);
    const width = Math.max(MIN_WIDTH_PERCENT / 100, b - a);

    return {
        left: Math.min(a, 1 - width) * 100,
        width: width * 100,
        overflows: rawEnd > 1,
    };
}

function clamp(value: number): number {
    if (Number.isNaN(value)) return 0;

    return Math.min(1, Math.max(0, value));
}
