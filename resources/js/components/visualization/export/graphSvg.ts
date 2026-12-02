import type { Entry, ExecutionGraph, GraphNode, Tone } from '../../../contracts/spinto';
import { describeStatus, formatDuration } from '../../ui';
import { entryState, formatTries, kindLabel } from '../../workflows/status';
import { NODE_HEIGHT, NODE_WIDTH, isTerminal, layoutGraph, readingOrder, type PlacedNode } from '../graphLayout';
import { type Heading, drawing, heading, kindGlyph, statusWord, text, textWidth, toneFill, toneText, wrap, zinc } from './svg';
import { STANDALONE_PADDING } from './standalone';

/**
 * The smallest a graph may be scaled to fit a page and still be read: below it, its 13px labels print smaller than
 * 8px, and a report lists the entries instead (`GraphList`).
 */
export const READABLE_SCALE = 0.62;

/** The width the image of this graph draws at, with the file's padding. */
export function graphWidth(graph: ExecutionGraph): number {
    return Math.max(layoutGraph(graph).width, 240) + STANDALONE_PADDING * 2;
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
 * The run's execution graph as `<svg>` markup, from the same layout the page draws (`layoutGraph`): node cards with
 * their status accent, kind, label, status word, tries and duration; connectors with arrowheads, dashed into the
 * frontier. Labels wrap, and every card grows to the height the longest one needs. Pure: the same graph always draws
 * the same markup. `standaloneSvg` makes it a file.
 */
export function graphDrawing(graph: ExecutionGraph, entries: Entry[], runTone: Tone, title?: Heading): string {
    const byId = new Map(entries.map((entry) => [entry.id, entry]));
    const cardHeight = Math.max(
        NODE_HEIGHT,
        ...graph.nodes.filter((node) => !isTerminal(node)).map((node) => (node.kind === 'frontier' ? frontierLines(node).length * 16 + 32 : card(node, byId.get(node.id)).height)),
    );
    const layout = layoutGraph(graph, cardHeight);
    const width = Math.max(layout.width, 240);
    const head = title ? heading(0, title, width) : null;
    const top = head?.height ?? 0;
    const height = top + Math.max(layout.height, 64);

    const edges = layout.edges
        .map((edge) =>
            edge.dashed
                ? `<path d="${edge.path}" fill="none" stroke="${zinc[300]}" stroke-width="1.5" stroke-dasharray="4 4" stroke-linecap="round"/>`
                : `<path d="${edge.path}" fill="none" stroke="${zinc[300]}" stroke-width="1.5" stroke-linecap="round" marker-end="url(#spinto-arrow)"/>`,
        )
        .join('');
    const nodes = layout.nodes.map((placed, index) => node(placed, byId.get(placed.node.id), runTone, index)).join('');

    const body = [
        head?.markup ?? '',
        `<defs><marker id="spinto-arrow" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M 0 0 L 8 4 L 0 8 z" fill="${zinc[300]}"/></marker></defs>`,
        `<rect x="0.5" y="${top + 0.5}" width="${width - 1}" height="${height - top - 1}" rx="12" fill="${zinc[50]}" stroke="${zinc[200]}"/>`,
        `<g transform="translate(0 ${top})">${edges}${nodes}</g>`,
    ].join('');

    return drawing(width, height, body);
}

/**
 * What an entry's card says, line by line, and how tall it has to be: the label at the top, then the status, with the
 * duration and tries on its line when they fit beside it and on a line of their own below it when they don't.
 */
function card(node: GraphNode, entry: Entry | undefined, width = NODE_WIDTH) {
    const { tone, label } = describeStatus({ status: entry ? entryState(entry) : (node.status ?? 'unknown'), raw: entry?.statusRaw });
    const tries = entry && entry.kind === 'step' && entry.tries > 1 ? `×${entry.tries}` : null;
    const duration = entry?.durationMs.state === 'value' ? formatDuration(entry.durationMs.value) : null;
    const trailing = (duration ? textWidth(duration, 12, true) + 6 : 0) + (tries ? textWidth(tries, 11) + 14 : 0);
    const lines = wrap(node.label, width - 43, 13);
    const apart = trailing > 0 && textWidth(label, 12) > width - 34 - trailing;
    const status = wrap(label, width - 34, 12);

    return { lines, tone, status, tries, duration, apart, height: 64 + (lines.length - 1) * 17 + (status.length - 1) * 16 + (apart ? 16 : 0) };
}

/** What the frontier says it doesn't know, on as many lines as it takes. */
function frontierLines(node: GraphNode, width = NODE_WIDTH): string[] {
    return wrap(node.label, width - 46, 12);
}

function node(placed: PlacedNode, entry: Entry | undefined, runTone: Tone, index: number): string {
    const { node, x, y, width, height } = placed;

    if (node.kind === 'start' || node.kind === 'end') {
        const tone = node.kind === 'end' ? runTone : 'neutral';
        const lines = wrap(node.label, width - 40, 12);
        const content = 14 + 6 + Math.max(...lines.map((line) => textWidth(line, 12)));
        const left = x + (width - content) / 2;
        const first = y + height / 2 + 4 - (lines.length - 1) * 7;

        return [
            `<rect x="${x + 0.5}" y="${y + 0.5}" width="${width - 1}" height="${height - 1}" rx="${(height - 1) / 2}" fill="#ffffff" stroke="${zinc[200]}"/>`,
            kindGlyph(node.kind, left, y + (height - 14) / 2, toneText[tone]),
            ...lines.map((line, number) => text(left + 20, first + number * 14, line, { size: 12, weight: 500, fill: toneText[tone] })),
        ].join('');
    }

    if (node.kind === 'frontier') {
        const lines = frontierLines(node, width);
        const first = y + height / 2 + 4 - (lines.length - 1) * 8;

        return [
            `<rect x="${x + 0.5}" y="${y + 0.5}" width="${width - 1}" height="${height - 1}" rx="8" fill="none" stroke="${zinc[300]}" stroke-dasharray="4 3"/>`,
            kindGlyph('frontier', x + 12, y + (height - 14) / 2, zinc[500]),
            ...lines.map((line, number) => text(x + 34, first + number * 16, line, { size: 12, fill: zinc[500] })),
        ].join('');
    }

    const { lines, tone, status, tries, duration, apart } = card(node, entry, width);
    const baseline = y + height - 13;
    const statusTop = baseline - (apart ? 16 : 0) - (status.length - 1) * 16;

    // The right end of the bottom line: the duration, then the tries badge before it.
    let right = x + width - 12;
    const trailing: string[] = [];

    if (duration) {
        trailing.push(text(right, baseline, duration, { size: 12, mono: true, fill: zinc[500], anchor: 'end' }));
        right -= textWidth(duration, 12, true) + 6;
    }

    if (tries) {
        const badge = textWidth(tries, 11) + 8;
        trailing.push(
            `<rect x="${right - badge}" y="${baseline - 11}" width="${badge}" height="15" rx="3" fill="#fef3c7"/>`,
            text(right - badge / 2, baseline, tries, { size: 11, weight: 500, fill: '#92400e', anchor: 'middle' }),
        );
    }

    const [firstStatus = '', ...moreStatus] = status;
    const clip = `spinto-node-${index}`;

    return [
        `<clipPath id="${clip}"><rect x="${x}" y="${y}" width="${width}" height="${height}" rx="8"/></clipPath>`,
        `<rect x="${x + 0.5}" y="${y + 0.5}" width="${width - 1}" height="${height - 1}" rx="8" fill="#ffffff" stroke="${zinc[200]}"/>`,
        `<rect x="${x}" y="${y}" width="3" height="${height}" fill="${toneFill[tone]}" clip-path="url(#${clip})"/>`,
        kindGlyph(node.kind, x + 12, y + 10, zinc[400]),
        ...lines.map((line, number) => text(x + 31, y + 22 + number * 17, line, { size: 13, weight: 500 })),
        statusWord(x + 12, statusTop, firstStatus, tone).markup,
        ...moreStatus.map((line, number) => text(x + 22, statusTop + (number + 1) * 16, line, { size: 12, fill: toneText[tone] })),
        ...trailing,
    ].join('');
}
