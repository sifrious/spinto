import type { EntryKind, GraphNodeKind, RunDetail, Tone } from '../../../contracts/spinto';
import { describeStatus, formatClock, formatDuration, formatOffset, toneFor } from '../../ui';
import { waterfall } from '../../traces/waterfall';
import type { AttemptTree } from '../../traces/types';
import { entryBar } from '../../workflows/bars';
import { eventWords, runEventStatus } from '../../workflows/ExecutionTimeline';
import { entryState, kindLabel } from '../../workflows/status';
import { groupTimeline, runSpan } from '../../workflows/timeline';
import type { BarSegment } from '../DurationBar';
import { type Span, placeSegment } from '../durationScale';
import { type Heading, drawing, heading, kindGlyph, statusWord, text, textWidth, toneDot, toneFill, toneText, wrap, zinc } from './svg';

/** One row of a time chart: what it is on the left, where its time went on the right. */
export interface ChartRow {
    key: string;
    /** How far the row is indented under the one it belongs to. */
    depth: number;
    glyph?: EntryKind | GraphNodeKind;
    title: string;
    /** A word after the status, such as the entry's kind. */
    detail?: string;
    status?: { label: string; tone: Tone };
    /** Right-aligned on the first line, such as the duration. */
    value?: string;
    segments: BarSegment[];
    /** A point in time instead of a bar, such as when the run was created. */
    marker?: { at: string; tone: Tone };
    caption?: string | null;
    /** A stretch with nothing recorded: worded and drawn quietly. */
    muted?: boolean;
}

/** The drawing's width: 960 pixels with the file's padding. */
const WIDTH = 928;
const LABEL_WIDTH = 300;
const AXIS_HEIGHT = 28;
const ROW_HEIGHT = 46;
const INDENT = 16;
const BAR_HEIGHT = 8;

/** A chart: rows on one time axis, what they show in words, and what it says when there are none. */
export interface Chart {
    span: Span | null;
    rows: ChartRow[];
    title: Heading;
    description: string;
    empty: string;
}

/**
 * A chart as `<svg>` markup: labels, status and duration on the left, bars on the right drawn as the page's
 * `DurationBar` draws them (work solid, waiting light, scheduled dashed, nothing recorded dotted), with offsets from
 * the start of the span along the top. Without a span, the rows say why there are no bars. `headed` draws the title
 * above it; a report, which titles its sections itself, leaves it off. Long titles, details and captions wrap, and
 * their row grows to hold them.
 */
export function chartDrawing({ span, rows, title, empty }: Chart, headed = true): string {
    const head = headed ? heading(0, title, WIDTH) : null;
    const top = head?.height ?? 0;
    const parts: string[] = [];
    let rowTop = top + AXIS_HEIGHT;

    for (const row of rows) {
        const drawn = chartRow(row, rowTop, span);

        parts.push(...drawn.parts);
        rowTop += drawn.height;
    }

    const height = rows.length === 0 ? top + AXIS_HEIGHT + ROW_HEIGHT : rowTop;
    const axis: string[] = [];

    if (span) {
        const total = Math.max(0, Date.parse(span.end) - Date.parse(span.start));

        for (let tick = 0; tick <= 4; tick += 1) {
            const tickX = BAR_LEFT + (BAR_WIDTH * tick) / 4;
            const label = tick === 0 ? '0' : formatDuration((total * tick) / 4);

            axis.push(
                `<line x1="${tickX}" y1="${top + AXIS_HEIGHT - 6}" x2="${tickX}" y2="${height}" stroke="${zinc[100]}"/>`,
                text(tickX, top + 12, label, {
                    size: 11,
                    fill: zinc[500],
                    mono: true,
                    anchor: tick === 0 ? 'start' : tick === 4 ? 'end' : 'middle',
                }),
            );
        }
    } else {
        axis.push(text(BAR_LEFT, top + 12, empty, { size: 11, fill: zinc[500], italic: true }));
    }

    axis.push(`<line x1="0" y1="${top + AXIS_HEIGHT - 6}" x2="${WIDTH}" y2="${top + AXIS_HEIGHT - 6}" stroke="${zinc[200]}"/>`);

    if (rows.length === 0) parts.push(text(0, top + AXIS_HEIGHT + 26, empty, { size: 12, fill: zinc[500], italic: true }));

    return drawing(WIDTH, height, [head?.markup ?? '', ...axis, ...parts].join(''));
}

const BAR_LEFT = LABEL_WIDTH + 24;
const BAR_WIDTH = WIDTH - BAR_LEFT;

/** One row drawn from `rowTop`, and how tall it grew: at least `ROW_HEIGHT`, more when its words take more lines. */
function chartRow(row: ChartRow, rowTop: number, span: Span | null): { parts: string[]; height: number } {
    const parts: string[] = [];
    const left = row.depth * INDENT;
    const titleLeft = left + (row.glyph ? 20 : 0);
    const size = row.muted ? 12 : 13;
    const valueWidth = row.value ? textWidth(row.value, 12, true) + 10 : 0;
    const titles = wrap(row.title, LABEL_WIDTH - titleLeft - valueWidth, size);
    const first = rowTop + 17;
    const second = first + (titles.length - 1) * (size + 4) + 17;
    let last = titles.length > 1 ? second - 17 : first;

    if (row.depth > 0) {
        parts.push(`<path d="M ${left - INDENT + 6} ${rowTop} V ${rowTop + 13} H ${left - 4}" fill="none" stroke="${zinc[300]}"/>`);
    }

    if (row.glyph) parts.push(kindGlyph(row.glyph, left, rowTop + 6, zinc[400]));

    titles.forEach((line, index) =>
        parts.push(
            text(titleLeft, first + index * (size + 4), line, {
                size,
                weight: row.muted ? 400 : 500,
                fill: row.muted ? zinc[600] : zinc[900],
                italic: row.muted,
            }),
        ),
    );

    if (row.value) parts.push(text(LABEL_WIDTH, first, row.value, { size: 12, mono: true, fill: zinc[500], anchor: 'end' }));

    // The status, then the detail after it on the same line when it fits, else on lines of its own below.
    let after = titleLeft;
    let next = second;

    if (row.status) {
        const [line = '', ...more] = wrap(row.status.label, LABEL_WIDTH - titleLeft - 10, 12);
        const word = statusWord(titleLeft, second, line, row.status.tone);

        parts.push(word.markup, ...more.map((rest, index) => text(titleLeft + 10, second + (index + 1) * 16, rest, { size: 12, fill: toneText[row.status!.tone] })));
        after = more.length === 0 ? titleLeft + word.width + 8 : LABEL_WIDTH;
        last = second + more.length * 16;
        next = last + 16;
    }

    if (row.detail) {
        const inline = textWidth(row.detail, 12) <= LABEL_WIDTH - after;
        const lines = inline ? [row.detail] : wrap(row.detail, LABEL_WIDTH - titleLeft, 12);
        const from = inline ? (row.status ? second : next) : row.status ? next : second;

        lines.forEach((line, index) => parts.push(text(inline ? after : titleLeft, from + index * 16, line, { size: 12, fill: zinc[500] })));
        last = Math.max(last, from + (lines.length - 1) * 16);
    }

    const captions = row.caption ? wrap(row.caption, BAR_WIDTH, 11) : [];

    captions.forEach((line, index) => parts.push(text(BAR_LEFT, second + 1 + index * 14, line, { size: 11, fill: zinc[500] })));

    const height = Math.max(ROW_HEIGHT, last + 12 - rowTop, captions.length > 0 ? second + 1 + (captions.length - 1) * 14 + 11 - rowTop : 0);

    if (span) {
        const barTop = rowTop + 10;

        parts.push(`<rect x="${BAR_LEFT}" y="${barTop}" width="${BAR_WIDTH}" height="${BAR_HEIGHT}" rx="${BAR_HEIGHT / 2}" fill="${zinc[200]}" opacity="0.7"/>`);

        for (const segment of row.segments) {
            const placed = placeSegment(span, segment.from, segment.to);
            const segmentX = BAR_LEFT + (placed.left / 100) * BAR_WIDTH;
            const segmentWidth = Math.max(2, (placed.width / 100) * BAR_WIDTH);
            const shape = `x="${segmentX}" y="${barTop}" width="${segmentWidth}" height="${BAR_HEIGHT}" rx="${BAR_HEIGHT / 2}"`;

            parts.push(
                segment.variant === 'work'
                    ? `<rect ${shape} fill="${toneFill[segment.tone]}"${segment.tone === 'success' ? ' opacity="0.85"' : ''}/>`
                    : segment.variant === 'waiting'
                      ? `<rect ${shape} fill="${toneFill[segment.tone]}" opacity="0.4"/>`
                      : segment.variant === 'scheduled'
                        ? `<rect ${shape} fill="#ffffff" stroke="${toneFill[segment.tone]}" stroke-dasharray="3 2"/>`
                        : `<rect ${shape} fill="#ffffff" stroke="${zinc[400]}" stroke-dasharray="1 2"/>`,
            );
        }

        if (row.marker) {
            const at = BAR_LEFT + (placeSegment(span, row.marker.at, row.marker.at).left / 100) * BAR_WIDTH;

            parts.push(`<circle cx="${at}" cy="${barTop + BAR_HEIGHT / 2}" r="5" fill="${toneDot[row.marker.tone]}" stroke="#ffffff" stroke-width="2"/>`);
        }
    }

    parts.push(`<line x1="0" y1="${rowTop + height - 0.5}" x2="${WIDTH}" y2="${rowTop + height - 0.5}" stroke="${zinc[100]}"/>`);

    return { parts, height };
}

/** A clock time in the viewer's time zone, the one a report states, named so a shared image says which it is: `01:16:31.120 EST`. */
const clock = (at: string) =>
    `${formatClock(at)} ${new Intl.DateTimeFormat('en-US', { timeZoneName: 'short' }).formatToParts(Date.parse(at)).find((part) => part.type === 'timeZoneName')?.value ?? ''}`.trimEnd();

/** The rows of the run's timeline, as the page groups it: entries in the order the run reached them, run events and gaps. */
export function timelineRows(detail: RunDetail, now: number): ChartRow[] {
    const readAt = detail.run.provenance.readAt;
    const origin = Date.parse(detail.run.createdAt);

    return groupTimeline(detail).flatMap((item): ChartRow[] => {
        if (item.type === 'gap') {
            return [
                {
                    key: item.key,
                    depth: 0,
                    title: `Nothing recorded for ${formatDuration(item.ms)}`,
                    segments: [
                        {
                            from: item.from,
                            to: item.to,
                            variant: 'gap',
                            tone: 'neutral',
                            label: 'nothing recorded',
                        },
                    ],
                    caption: `No entry was in progress from ${clock(item.from)} to ${clock(item.to)}.`,
                    muted: true,
                },
            ];
        }

        if (item.type === 'run') {
            return item.events.map((event) => ({
                key: `${item.key}:${event.seq}`,
                depth: 0,
                title: eventWords[event.kind] ?? event.label,
                value: formatOffset(Date.parse(event.at) - origin),
                segments: [],
                marker: { at: event.at, tone: toneFor(runEventStatus[event.kind]) },
                caption: event.detail,
            }));
        }

        const { entry } = item;
        const bar = entryBar(entry, readAt, now);
        const status = describeStatus({
            status: entryState(entry),
            raw: entry.statusRaw,
        });
        const duration = entry.durationMs.state === 'value' ? formatDuration(entry.durationMs.value) : null;

        return [
            {
                key: item.key,
                depth: 0,
                glyph: entry.kind,
                title: entry.name,
                detail: kindLabel(entry.kind, entry.kindRaw),
                status: { label: status.label, tone: status.tone },
                value: duration ?? undefined,
                segments: bar.segments,
                caption: bar.caption,
            },
        ];
    });
}

/** The attempt tree's rows, as the waterfall flattens it: job attempts, the advances each ran, the step tries each advance ran. */
export function attemptRows(tree: AttemptTree, readAt: string): { span: Span | null; rows: ChartRow[] } {
    const { span, rows } = waterfall(tree, readAt);

    return {
        span,
        rows: rows.map((row) => {
            const status = describeStatus({ status: row.status });

            return {
                key: row.key,
                depth: row.depth,
                title: row.title,
                detail: row.subtitle,
                status: { label: status.label, tone: status.tone },
                value: row.durationMs === null ? undefined : `${formatDuration(row.durationMs)}${row.open ? ' so far' : ''}`,
                segments:
                    row.from && row.to
                        ? [
                              {
                                  from: row.from,
                                  to: row.to,
                                  variant: row.open ? 'waiting' : 'work',
                                  tone: status.tone,
                                  open: row.open,
                                  label: row.subtitle,
                              },
                          ]
                        : [],
                caption: row.error?.firstLine ?? row.missing,
            } satisfies ChartRow;
        }),
    };
}

/** The run's timeline as a chart, on the span the page uses: created until finished or read. */
export function timelineChart(detail: RunDetail, now: number, title: Heading): Chart {
    const rows = timelineRows(detail, now);
    const entries = rows.filter((row) => row.glyph).length;

    return {
        span: runSpan(detail),
        rows,
        title,
        description: `The run's timeline: ${entries} ${entries === 1 ? 'entry' : 'entries'} on one time axis from when the run was created, with offsets along the top.`,
        empty: 'The run has recorded nothing yet.',
    };
}

/** The attempt tree as a chart: each row's bar on the span from the first start to the last end. */
export function attemptTreeChart(tree: AttemptTree, readAt: string, title: Heading): Chart {
    const { span, rows } = attemptRows(tree, readAt);
    const jobs = rows.filter((row) => row.depth === 0).length;

    return {
        span,
        rows,
        title,
        description: `The run's attempt tree: ${jobs} job ${jobs === 1 ? 'attempt' : 'attempts'}, the advances each ran and the step tries each advance ran, on one time axis.`,
        empty: tree.jobAttempts.length === 0 ? 'Spinto has observed no job attempts for this run.' : 'Spinto knows no times for these attempts.',
    };
}

/**
 * A chart for paper: drawings of at most about `budget` pixels of rows each, every one with the axis, so a long chart
 * breaks between images instead of through a row. The rows are shared out evenly by height, so no page carries a lone
 * row. Untitled, because the report titles the section.
 */
export function chartPages(chart: Chart, budget = 20 * ROW_HEIGHT): string[] {
    const heights = chart.rows.map((row) => chartRow(row, 0, chart.span).height);
    const total = heights.reduce((sum, height) => sum + height, 0);
    const count = Math.max(1, Math.ceil(total / budget));
    const groups: ChartRow[][] = Array.from({ length: count }, () => []);
    let above = 0;

    chart.rows.forEach((row, index) => {
        // A row goes on the page its middle falls on, when the pages share the height equally.
        groups[Math.min(count - 1, Math.floor(((above + heights[index]! / 2) * count) / total))]!.push(row);
        above += heights[index]!;
    });

    return groups.filter((group, index) => group.length > 0 || index === 0).map((group) => chartDrawing({ ...chart, rows: group }, false));
}
