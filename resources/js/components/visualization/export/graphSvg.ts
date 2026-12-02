import type { Entry, ExecutionGraph, GraphNode, Tone } from '../../../contracts/spinto';
import { describeStatus, formatDuration } from '../../ui';
import { entryState, formatTries, kindLabel } from '../../workflows/status';
import { NODE_HEIGHT, NODE_WIDTH, type GraphDirection, isTerminal, layoutGraph, readingOrder, type PlacedNode } from '../graphLayout';
import { type Heading, drawing, heading, kindGlyph, statusWord, text, textWidth, toneFill, toneText, wrap, zinc } from './svg';
import { STANDALONE_PADDING } from './standalone';

/**
 * The smallest a graph may be scaled to fit a page and still be read: its 12px status words print at about 8pt. A
 * report that can't fit the graph even top to bottom lists the entries instead (`GraphList`).
 */
export const READABLE_SCALE = 0.85;

/** The width the image of this graph draws at, with the file's padding. */
export function graphWidth(graph: ExecutionGraph, direction: GraphDirection = 'across'): number {
    return Math.max(layoutGraph(graph, { direction }).width, 240) + STANDALONE_PADDING * 2;
}

/** Whether the graph's image stays readable scaled down to `available` pixels wide. */
export function graphFits(graph: ExecutionGraph, available: number, direction: GraphDirection = 'across'): boolean {
    return available / graphWidth(graph, direction) >= READABLE_SCALE;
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
 * frontier. Labels wrap, and every card grows to the height the longest one needs. `down` lays it out top to bottom.
 * Pure: the same graph always draws the same markup. `standaloneSvg` makes it a file.
 */
export function graphDrawing(
    graph: ExecutionGraph,
    entries: Entry[],
    runTone: Tone,
    { title, direction = 'across' }: { title?: Heading; direction?: GraphDirection } = {},
): string {
    const drawn = drawGraph(graph, entries, runTone, direction);
    const head = title ? heading(0, title, drawn.width) : null;
    const top = head?.height ?? 0;

    return drawing(drawn.width, top + drawn.height, [head?.markup ?? '', panel(drawn.width, drawn.height, top, drawn.body)].join(''));
}

/**
 * A Letter page inside its margins, in CSS pixels, for the printed graph: as wide as the report, `first` tall under the
 * section's heading, and `height` tall on a page of its own.
 */
export const GRAPH_PAGE = { width: 700, first: 840, height: 900 };

/**
 * The smallest a graph may be scaled to print on one page instead of two. Its 13px labels then print at about 7.3pt and
 * its 12px status words at about 6.8pt.
 */
export const ONE_PAGE_SCALE = 0.75;

/**
 * The graph for paper: top to bottom, in drawings that break between rows of entries, so a long run continues on the
 * next page instead of shrinking to fit one, and the width each prints at as a file. A graph that fits one page at
 * `ONE_PAGE_SCALE` or more prints whole on it. Otherwise each page takes as many rows as fit, and the last keeps at least
 * three. Untitled, because the report titles the section.
 */
export function graphPages(graph: ExecutionGraph, entries: Entry[], runTone: Tone, page = GRAPH_PAGE): { drawings: string[]; width: number } {
    const drawn = drawGraph(graph, entries, runTone, 'down');
    // The rows from `start` to `end`, and the connectors that reach into them, cut off at those edges.
    const sheet = (start: number, end: number) => {
        const parts = drawn.parts.filter((part) => (part.node ? part.top >= start && part.top < end : part.bottom > start && part.top < end));

        return drawing(drawn.width, end - start, panel(drawn.width, end - start, 0, `<g transform="translate(0 ${-start})">${parts.map((part) => part.markup).join('')}</g>`));
    };
    // The file adds its padding all round. Wider than the page, it prints narrower, and its rows shorter.
    const padding = 2 * STANDALONE_PADDING;
    const fit = Math.min(1, page.width / (drawn.width + padding));
    const whole = Math.min(fit, page.first / (drawn.height + padding));

    if (whole >= ONE_PAGE_SCALE) return { drawings: [sheet(0, drawn.height)], width: Math.floor((drawn.width + padding) * whole) };

    const ends: number[] = [];
    let start = 0;
    const room = () => (ends.length === 0 ? page.first : page.height) / fit - padding;

    while (drawn.height - start > room()) {
        // The last gap between rows that fits, or the next one when a single row is taller than the page.
        const end = drawn.gaps.filter((gap) => gap > start && gap <= start + room()).at(-1) ?? drawn.gaps.find((gap) => gap > start);

        if (end === undefined) break;
        ends.push(end);
        start = end;
    }

    // The last page keeps at least three rows, taken from the page before it.
    const three = drawn.gaps.at(-3);
    if (ends.length > 0 && three !== undefined && three < ends.at(-1)! && three > (ends.at(-2) ?? 0)) ends[ends.length - 1] = three;

    const edges = [0, ...ends, drawn.height];

    return { drawings: edges.slice(1).map((end, index) => sheet(edges[index]!, end)), width: Math.floor((drawn.width + padding) * fit) };
}

/** The graph's panel: its arrowhead, a rounded background and border, and the drawing on it from `top`. */
function panel(width: number, height: number, top: number, body: string): string {
    return [
        `<defs><marker id="spinto-arrow" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M 0 0 L 8 4 L 0 8 z" fill="${zinc[300]}"/></marker></defs>`,
        `<rect x="0.5" y="${top + 0.5}" width="${width - 1}" height="${height - 1}" rx="12" fill="${zinc[50]}" stroke="${zinc[200]}"/>`,
        top > 0 ? `<g transform="translate(0 ${top})">${body}</g>` : body,
    ].join('');
}

/** The cards and connectors, how big they draw, and where the gaps between rows fall when it reads top to bottom. */
function drawGraph(graph: ExecutionGraph, entries: Entry[], runTone: Tone, direction: GraphDirection) {
    const byId = new Map(entries.map((entry) => [entry.id, entry]));
    const cardHeight = Math.max(
        NODE_HEIGHT,
        ...graph.nodes.filter((node) => !isTerminal(node)).map((node) => (node.kind === 'frontier' ? frontierLines(node).length * 16 + 32 : card(node, byId.get(node.id)).height)),
    );
    const layout = layoutGraph(graph, { nodeHeight: cardHeight, direction });
    const byNode = new Map(layout.nodes.map((placed) => [placed.node.id, placed]));
    const edges = layout.edges.map((edge) => {
        const ends = [byNode.get(edge.from)!, byNode.get(edge.to)!];

        return {
            node: false,
            top: Math.min(...ends.map((end) => end.y + end.height / 2)),
            bottom: Math.max(...ends.map((end) => end.y + end.height / 2)),
            markup: edge.dashed
                ? `<path d="${edge.path}" fill="none" stroke="${zinc[300]}" stroke-width="1.5" stroke-dasharray="4 4" stroke-linecap="round"/>`
                : `<path d="${edge.path}" fill="none" stroke="${zinc[300]}" stroke-width="1.5" stroke-linecap="round" marker-end="url(#spinto-arrow)"/>`,
        };
    });
    const nodes = layout.nodes.map((placed, index) => ({
        node: true,
        top: placed.y,
        bottom: placed.y + placed.height,
        markup: node(placed, byId.get(placed.node.id), runTone, index),
    }));
    const parts = [...edges, ...nodes];
    const rows = [...new Set(layout.nodes.map((placed) => placed.node.column))].map((column) => {
        const placed = layout.nodes.filter((candidate) => candidate.node.column === column);

        return { top: Math.min(...placed.map((each) => each.y)), bottom: Math.max(...placed.map((each) => each.y + each.height)) };
    });

    return {
        width: Math.max(layout.width, 240),
        height: Math.max(layout.height, 64),
        body: parts.map((part) => part.markup).join(''),
        parts,
        gaps: rows.slice(1).map((row, index) => (rows[index]!.bottom + row.top) / 2),
    };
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
