import { inflateSync } from 'node:zlib';

type Matrix = [number, number, number, number, number, number];

const multiply = ([a, b, c, d, e, f]: Matrix, [A, B, C, D, E, F]: Matrix): Matrix => [
    a * A + b * C,
    a * B + b * D,
    c * A + d * C,
    c * B + d * D,
    e * A + f * C + E,
    e * B + f * D + F,
];

/**
 * What a PDF paints over its sheets' margins in a dark colour, such as the black bands a dark color scheme leaves
 * around a light page. Reads every page's drawing commands (Chromium writes them Flate-compressed) and samples a point
 * inside each margin corner, `inset` points in from the edge: a filled shape darker than mid grey that covers one of
 * them is reported. Text in the margin, such as page numbers, isn't a fill and isn't counted.
 */
export function darkMargins(pdf: Buffer, inset = 6): string[] {
    const text = pdf.toString('latin1');
    const sizes = [...text.matchAll(/\/MediaBox\s*\[\s*0 0 ([\d.]+) ([\d.]+)\s*\]/g)].map(([, width, height]) => [Number(width), Number(height)] as const);
    const [width, height] = sizes[0] ?? [612, 792];
    const points = [
        [inset, inset],
        [width - inset, inset],
        [inset, height - inset],
        [width - inset, height - inset],
    ];
    const found: string[] = [];

    for (const match of text.matchAll(/stream\r?\n/g)) {
        const start = match.index + match[0].length;
        let commands: string;

        try {
            commands = inflateSync(pdf.subarray(start, text.indexOf('endstream', start))).toString('latin1');
        } catch {
            continue;
        }

        const stack: Matrix[] = [];
        let matrix: Matrix = [1, 0, 0, 1, 0, 0];
        let fill = 0;
        let rectangles: Array<[number, number, number, number]> = [];
        let operands: number[] = [];
        let inText = false;

        for (const token of commands.split(/\s+/)) {
            if (token === 'BT') inText = true;
            if (token === 'ET') inText = false;
            if (inText || token === '') continue;

            const number = Number(token);

            if (!Number.isNaN(number) && /^[-+.\d]/.test(token)) {
                operands.push(number);
                continue;
            }

            if (token === 'q') stack.push(matrix);
            else if (token === 'Q') matrix = stack.pop() ?? [1, 0, 0, 1, 0, 0];
            else if (token === 'cm' && operands.length >= 6) matrix = multiply(operands.slice(-6) as Matrix, matrix);
            else if (token === 'rg' && operands.length >= 3) fill = operands.slice(-3).reduce((sum, value, index) => sum + value * [0.2126, 0.7152, 0.0722][index]!, 0);
            else if (token === 'g' && operands.length >= 1) fill = operands.at(-1)!;
            else if (token === 're' && operands.length >= 4) {
                const [x, y, w, h] = operands.slice(-4) as [number, number, number, number];
                const corners = [
                    [x, y],
                    [x + w, y + h],
                ].map(([px, py]) => [matrix[0] * px! + matrix[2] * py! + matrix[4], matrix[1] * px! + matrix[3] * py! + matrix[5]]);
                rectangles.push([
                    Math.min(corners[0]![0]!, corners[1]![0]!),
                    Math.min(corners[0]![1]!, corners[1]![1]!),
                    Math.max(corners[0]![0]!, corners[1]![0]!),
                    Math.max(corners[0]![1]!, corners[1]![1]!),
                ]);
            } else if (['f', 'f*', 'F', 'b', 'b*', 'B', 'B*'].includes(token)) {
                for (const [left, bottom, right, top] of rectangles) {
                    const covered = points.filter(([px, py]) => px! >= left && px! <= right && py! >= bottom && py! <= top);

                    if (fill < 0.5 && covered.length > 0)
                        found.push(`a fill of ${fill.toFixed(2)} luminance over the margin at ${covered.map((point) => point.join(',')).join(' and ')}`);
                }
                rectangles = [];
            } else if (token === 'n') rectangles = [];

            operands = [];
        }
    }

    return found;
}
