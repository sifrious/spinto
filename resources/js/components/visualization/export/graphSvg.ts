import type { Entry, ExecutionGraph, Tone } from '../../../contracts/spinto';
import { describeStatus, formatDuration } from '../../ui';
import { entryState, formatTries, kindLabel } from '../../workflows/status';
import { layoutGraph, readingOrder, type PlacedNode } from '../graphLayout';
import { HEADING_HEIGHT, type Heading, fit, heading, kindGlyph, statusWord, svgDocument, text, textWidth, toneFill, toneText, zinc } from './svg';

/** The margin around the graph's box. */
const MARGIN = 16;

/**
 * The smallest a graph may be scaled to fit a page and still be read: below it, its 13px labels print smaller than
 * 8px, and a report lists the entries instead (`GraphList`).
 */
export const READABLE_SCALE = 0.62;

/** The width the image of this graph draws at. */
export function graphWidth(graph: ExecutionGraph): number {
    return layoutGraph(graph).width + MARGIN * 2;
}

/** Whether the graph's image stays readable scaled down to `available` pixels wide. */
export function graphFits(graph: ExecutionGraph, available: number): boolean {
    return available / graphWidth(graph) >= READABLE_SCALE;
}

/** The graph in words, in reading order, for an image's description and alt text. */
export function graphDescription(graph: ExecutionGraph, entries: Entry[]): string {
    const byId = new Map(entries.map((entry) => [entry.id, entry]));
    const parts = readingOrder(graph).map((node) => {
        const entry = byId.get(node.id);

        if (!entry) return node.label;

        const status = describeStatus({
            status: entryState(entry),
            raw: entry.statusRaw,
        }).label.toLowerCase();
        const tries = entry.kind === 'step' && entry.tries > 1 ? `, ${formatTries(entry.tries)}` : '';

        return `${kindLabel(entry.kind, entry.kindRaw)} ${node.label} (${status}${tries})`;
    });

    return parts.length === 0 ? 'The run has recorded nothing yet.' : `In the order the store recorded them: ${parts.join(', then ')}.`;
}

/**
 * The run's execution graph as a standalone SVG document, from the same layout the page draws (`layoutGraph`): node
 * cards with their status accent, kind, label, status word, tries and duration; connectors with arrowheads, dashed
 * into the frontier. Pure: the same graph always draws the same image.
 */
export function graphSvg(graph: ExecutionGraph, entries: Entry[], runTone: Tone, title?: Heading): string {
    const layout = layoutGraph(graph);
    const byId = new Map(entries.map((entry) => [entry.id, entry]));
    const top = (title ? HEADING_HEIGHT : 0) + MARGIN;
    const width = Math.max(layout.width, 240) + MARGIN * 2;
    const height = top + Math.max(layout.height, 64) + MARGIN;

    const edges = layout.edges
        .map((edge) =>
            edge.dashed
                ? `<path d="${edge.path}" fill="none" stroke="${zinc[300]}" stroke-width="1.5" stroke-dasharray="4 4" stroke-linecap="round"/>`
                : `<path d="${edge.path}" fill="none" stroke="${zinc[300]}" stroke-width="1.5" stroke-linecap="round" marker-end="url(#spinto-arrow)"/>`,
        )
        .join('');
    const nodes = layout.nodes.map((placed, index) => node(placed, byId.get(placed.node.id), runTone, index)).join('');

    const body = [
        title ? heading(MARGIN, title, width - MARGIN * 2) : '',
        `<defs><marker id="spinto-arrow" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M 0 0 L 8 4 L 0 8 z" fill="${zinc[300]}"/></marker></defs>`,
        `<rect x="${MARGIN - 0.5}" y="${top - 0.5}" width="${width - MARGIN * 2 + 1}" height="${height - top - MARGIN + 1}" rx="12" fill="${zinc[50]}" stroke="${zinc[200]}"/>`,
        `<g transform="translate(${MARGIN} ${top})">${edges}${nodes}</g>`,
    ].join('');

    return svgDocument({
        width,
        height,
        title: title?.title ?? 'Execution graph',
        description: graphDescription(graph, entries),
        body,
    });
}

function node(placed: PlacedNode, entry: Entry | undefined, runTone: Tone, index: number): string {
    const { node, x, y, width, height } = placed;

    if (node.kind === 'start' || node.kind === 'end') {
        const tone = node.kind === 'end' ? runTone : 'neutral';
        const label = fit(node.label, width - 44, 12);
        const content = 14 + 6 + textWidth(label, 12);
        const left = x + (width - content) / 2;

        return [
            `<rect x="${x + 0.5}" y="${y + 0.5}" width="${width - 1}" height="${height - 1}" rx="${(height - 1) / 2}" fill="#ffffff" stroke="${zinc[200]}"/>`,
            kindGlyph(node.kind, left, y + (height - 14) / 2, toneText[tone]),
            text(left + 20, y + height / 2 + 4, label, {
                size: 12,
                weight: 500,
                fill: toneText[tone],
            }),
        ].join('');
    }

    if (node.kind === 'frontier') {
        const lines = wrap(node.label, width - 46, 12, 2);
        const first = y + height / 2 + 4 - (lines.length - 1) * 8;

        return [
            `<rect x="${x + 0.5}" y="${y + 0.5}" width="${width - 1}" height="${height - 1}" rx="8" fill="none" stroke="${zinc[300]}" stroke-dasharray="4 3"/>`,
            kindGlyph('frontier', x + 12, y + (height - 14) / 2, zinc[500]),
            ...lines.map((line, number) => text(x + 34, first + number * 16, line, { size: 12, fill: zinc[500] })),
        ].join('');
    }

    const state = entry ? entryState(entry) : (node.status ?? 'unknown');
    const { tone, label } = describeStatus({
        status: state,
        raw: entry?.statusRaw,
    });
    const tries = entry && entry.kind === 'step' && entry.tries > 1 ? `×${entry.tries}` : null;
    const duration = entry?.durationMs.state === 'value' ? formatDuration(entry.durationMs.value) : null;
    const baseline = y + height - 13;

    // The right end of the second line: the duration, then the tries badge before it.
    let right = x + width - 12;
    const trailing: string[] = [];

    if (duration) {
        trailing.push(
            text(right, baseline, duration, {
                size: 12,
                mono: true,
                fill: zinc[500],
                anchor: 'end',
            }),
        );
        right -= textWidth(duration, 12, true) + 6;
    }

    if (tries) {
        const badge = textWidth(tries, 11) + 8;
        trailing.push(
            `<rect x="${right - badge}" y="${baseline - 11}" width="${badge}" height="15" rx="3" fill="#fef3c7"/>`,
            text(right - badge / 2, baseline, tries, {
                size: 11,
                weight: 500,
                fill: '#92400e',
                anchor: 'middle',
            }),
        );
        right -= badge + 6;
    }

    const status = statusWord(x + 12, baseline, fit(label, right - x - 22, 12), tone);
    const clip = `spinto-node-${index}`;

    return [
        `<clipPath id="${clip}"><rect x="${x}" y="${y}" width="${width}" height="${height}" rx="8"/></clipPath>`,
        `<rect x="${x + 0.5}" y="${y + 0.5}" width="${width - 1}" height="${height - 1}" rx="8" fill="#ffffff" stroke="${zinc[200]}"/>`,
        `<rect x="${x}" y="${y}" width="3" height="${height}" fill="${toneFill[tone]}" clip-path="url(#${clip})"/>`,
        kindGlyph(node.kind, x + 12, y + 10, zinc[400]),
        text(x + 31, y + 22, fit(node.label, width - 43, 13), {
            size: 13,
            weight: 500,
        }),
        status.markup,
        ...trailing,
    ].join('');
}

/** Words on at most `lines` lines of `width` pixels, the last one shortened when they don't all fit. */
function wrap(content: string, width: number, size: number, lines: number): string[] {
    const result: string[] = [];
    let line = '';

    for (const word of content.split(/\s+/)) {
        const next = line === '' ? word : `${line} ${word}`;

        if (textWidth(next, size) <= width || line === '') {
            line = next;
        } else {
            result.push(line);
            line = word;
        }
    }

    result.push(line);

    if (result.length <= lines) return result;

    return [...result.slice(0, lines - 1), fit(result.slice(lines - 1).join(' '), width, size).replace(/…?$/, '…')];
}
