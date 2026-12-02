/**
 * Plain geometry shared by every field: rectangles, routed connectors, curves sampled into points, and the point a
 * given fraction along a line. Lines are kept as points, so a motion cue can draw part of one or move a dot along it
 * at any timestamp without asking the browser to measure a path.
 */

export type Point = readonly [number, number];

export interface Rect {
    x: number;
    y: number;
    width: number;
    height: number;
}

export const centreOf = (rect: Rect): Point => [rect.x + rect.width / 2, rect.y + rect.height / 2];

/** Coordinates are rounded to tenths, so the same layout prints the same numbers everywhere. */
export const round = (value: number) => Math.round(value * 10) / 10;

export function pathOf(points: readonly Point[]): string {
    return points.map(([x, y], index) => `${index === 0 ? 'M' : 'L'}${round(x)} ${round(y)}`).join('');
}

export function lengthOf(points: readonly Point[]): number {
    let total = 0;

    for (let index = 1; index < points.length; index++) {
        total += Math.hypot(points[index]![0] - points[index - 1]![0], points[index]![1] - points[index - 1]![1]);
    }

    return total;
}

/** The point `fraction` of the way along a line, by distance travelled. */
export function pointAt(points: readonly Point[], fraction: number): Point {
    if (points.length === 0) return [0, 0];
    if (points.length === 1 || fraction <= 0) return points[0]!;

    let remaining = Math.min(fraction, 1) * lengthOf(points);

    for (let index = 1; index < points.length; index++) {
        const [x1, y1] = points[index - 1]!;
        const [x2, y2] = points[index]!;
        const segment = Math.hypot(x2 - x1, y2 - y1);

        if (remaining <= segment) {
            const t = segment === 0 ? 0 : remaining / segment;

            return [x1 + (x2 - x1) * t, y1 + (y2 - y1) * t];
        }

        remaining -= segment;
    }

    return points[points.length - 1]!;
}

/** The first `fraction` of a line, for drawing it as it is traced. */
export function prefixOf(points: readonly Point[], fraction: number): Point[] {
    if (fraction >= 1) return [...points];
    if (fraction <= 0 || points.length < 2) return points.slice(0, 1);

    let remaining = fraction * lengthOf(points);
    const out: Point[] = [points[0]!];

    for (let index = 1; index < points.length; index++) {
        const [x1, y1] = points[index - 1]!;
        const [x2, y2] = points[index]!;
        const segment = Math.hypot(x2 - x1, y2 - y1);

        if (remaining <= segment) {
            const t = segment === 0 ? 0 : remaining / segment;
            out.push([x1 + (x2 - x1) * t, y1 + (y2 - y1) * t]);

            return out;
        }

        out.push(points[index]!);
        remaining -= segment;
    }

    return out;
}

/** A cubic Bézier from `a` to `b` that leaves and arrives horizontally, sampled into points. */
export function horizontalCurve(a: Point, b: Point, samples = 20): Point[] {
    const bend = (b[0] - a[0]) / 2;

    return cubic(a, [a[0] + bend, a[1]], [b[0] - bend, b[1]], b, samples);
}

/** A quadratic arc from `a` to `b` that bows to one side by `bow` times its length, sampled into points. */
export function arc(a: Point, b: Point, bow: number, samples = 20): Point[] {
    const [mx, my] = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
    const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    const control: Point = [mx - dy * bow, my + dx * bow];
    const points: Point[] = [];

    for (let index = 0; index <= samples; index++) {
        const t = index / samples;
        const u = 1 - t;
        points.push([u * u * a[0] + 2 * u * t * control[0] + t * t * b[0], u * u * a[1] + 2 * u * t * control[1] + t * t * b[1]]);
    }

    return points;
}

function cubic(a: Point, c1: Point, c2: Point, b: Point, samples: number): Point[] {
    const points: Point[] = [];

    for (let index = 0; index <= samples; index++) {
        const t = index / samples;
        const u = 1 - t;
        points.push([
            u * u * u * a[0] + 3 * u * u * t * c1[0] + 3 * u * t * t * c2[0] + t * t * t * b[0],
            u * u * u * a[1] + 3 * u * u * t * c1[1] + 3 * u * t * t * c2[1] + t * t * t * b[1],
        ]);
    }

    return points;
}

/**
 * An orthogonal connector from box `a` to box `b`: straight when one box sits level with or plumb to the other, one
 * elbow otherwise. It leaves and enters on the sides that face each other.
 */
export function route(a: Rect, b: Rect): Point[] {
    const [acx, acy] = centreOf(a);
    const [bcx, bcy] = centreOf(b);
    const level = b.y <= acy && acy <= b.y + b.height && a.height <= b.height ? acy : a.y <= bcy && bcy <= a.y + a.height && b.height <= a.height ? bcy : null;
    const plumb = b.x <= acx && acx <= b.x + b.width && a.width <= b.width ? acx : a.x <= bcx && bcx <= a.x + a.width && b.width <= a.width ? bcx : null;

    if (b.x >= a.x + a.width) {
        if (level !== null) return [[a.x + a.width, level], [b.x, level]];
        const mid = (a.x + a.width + b.x) / 2;

        return [[a.x + a.width, acy], [mid, acy], [mid, bcy], [b.x, bcy]];
    }

    if (b.x + b.width <= a.x) {
        if (level !== null) return [[a.x, level], [b.x + b.width, level]];
        const mid = (b.x + b.width + a.x) / 2;

        return [[a.x, acy], [mid, acy], [mid, bcy], [b.x + b.width, bcy]];
    }

    if (b.y >= a.y + a.height) {
        if (plumb !== null) return [[plumb, a.y + a.height], [plumb, b.y]];
        const mid = (a.y + a.height + b.y) / 2;

        return [[acx, a.y + a.height], [acx, mid], [bcx, mid], [bcx, b.y]];
    }

    if (plumb !== null) return [[plumb, a.y], [plumb, b.y + b.height]];
    const mid = (b.y + b.height + a.y) / 2;

    return [[acx, a.y], [acx, mid], [bcx, mid], [bcx, b.y + b.height]];
}

/** A small open arrowhead at the end of a line, pointing the way the line arrives. */
export function arrowhead(points: readonly Point[], size = 6): string {
    if (points.length < 2) return '';

    const [x1, y1] = points[points.length - 2]!;
    const [x2, y2] = points[points.length - 1]!;
    const angle = Math.atan2(y2 - y1, x2 - x1);
    const left: Point = [x2 - size * Math.cos(angle - 0.5), y2 - size * Math.sin(angle - 0.5)];
    const right: Point = [x2 - size * Math.cos(angle + 0.5), y2 - size * Math.sin(angle + 0.5)];

    return pathOf([left, [x2, y2], right]);
}

/** Roughly how wide a label is, without a font engine: average advance times length. */
export function textWidth(text: string, size: number, mono = false): number {
    return text.length * size * (mono ? 0.62 : 0.56);
}
