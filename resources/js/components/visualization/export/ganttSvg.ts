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
import { HEADING_HEIGHT, type Heading, fit, heading, kindGlyph, statusWord, svgDocument, text, textWidth, toneDot, toneFill, zinc } from './svg';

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

const WIDTH = 960;
const MARGIN = 16;
const LABEL_WIDTH = 300;
const AXIS_HEIGHT = 28;
const ROW_HEIGHT = 46;
const INDENT = 16;
const BAR_HEIGHT = 8;

/**
 * Rows on one time axis as a standalone SVG document: labels, status and duration on the left, bars on the right
 * drawn as the page's `DurationBar` draws them (work solid, waiting light, scheduled dashed, nothing recorded
 * dotted), with offsets from the start of the span along the top. Without a span, the rows say why there are no bars.
 */
export function chartSvg({
    span,
    rows,
    title,
    description,
    empty,
    headed = true,
}: {
    span: Span | null;
    rows: ChartRow[];
    title: Heading;
    description: string;
    empty: string;
    /** Draws the title above the chart. A report, which titles its sections itself, leaves it off. */
    headed?: boolean;
}): string {
    const top = (headed ? HEADING_HEIGHT : 0) + MARGIN;
    const barLeft = MARGIN + LABEL_WIDTH + 24;
    const barWidth = WIDTH - MARGIN - barLeft;
    const height = top + AXIS_HEIGHT + Math.max(1, rows.length) * ROW_HEIGHT + MARGIN;
    const x = (at: string) => {
        const placed = placeSegment(span!, at, at);

        return barLeft + (placed.left / 100) * barWidth;
    };

    const parts: string[] = headed ? [heading(MARGIN, title, WIDTH - MARGIN * 2)] : [];

    if (span) {
        const total = Math.max(0, Date.parse(span.end) - Date.parse(span.start));

        for (let tick = 0; tick <= 4; tick += 1) {
            const tickX = barLeft + (barWidth * tick) / 4;
            const label = tick === 0 ? '0' : formatDuration((total * tick) / 4);

            parts.push(
                `<line x1="${tickX}" y1="${top + AXIS_HEIGHT - 6}" x2="${tickX}" y2="${height - MARGIN}" stroke="${zinc[100]}"/>`,
                text(tickX, top + 12, label, {
                    size: 11,
                    fill: zinc[500],
                    mono: true,
                    anchor: tick === 0 ? 'start' : tick === 4 ? 'end' : 'middle',
                }),
            );
        }
    } else {
        parts.push(
            text(barLeft, top + 12, empty, {
                size: 11,
                fill: zinc[500],
                italic: true,
            }),
        );
    }

    parts.push(`<line x1="${MARGIN}" y1="${top + AXIS_HEIGHT - 6}" x2="${WIDTH - MARGIN}" y2="${top + AXIS_HEIGHT - 6}" stroke="${zinc[200]}"/>`);

    rows.forEach((row, index) => {
        const rowTop = top + AXIS_HEIGHT + index * ROW_HEIGHT;
        const left = MARGIN + row.depth * INDENT;
        const first = rowTop + 17;
        const second = rowTop + 34;
        const valueWidth = row.value ? textWidth(row.value, 12, true) + 10 : 0;
        const titleLeft = left + (row.glyph ? 20 : 0);

        if (row.depth > 0) {
            parts.push(`<path d="M ${left - INDENT + 6} ${rowTop} V ${rowTop + 13} H ${left - 4}" fill="none" stroke="${zinc[300]}"/>`);
        }

        if (row.glyph) parts.push(kindGlyph(row.glyph, left, rowTop + 6, zinc[400]));

        parts.push(
            text(titleLeft, first, fit(row.title, MARGIN + LABEL_WIDTH - titleLeft - valueWidth, row.muted ? 12 : 13), {
                size: row.muted ? 12 : 13,
                weight: row.muted ? 400 : 500,
                fill: row.muted ? zinc[600] : zinc[900],
                italic: row.muted,
            }),
        );

        if (row.value)
            parts.push(
                text(MARGIN + LABEL_WIDTH, first, row.value, {
                    size: 12,
                    mono: true,
                    fill: zinc[500],
                    anchor: 'end',
                }),
            );

        let after = titleLeft;

        if (row.status) {
            const word = statusWord(titleLeft, second, fit(row.status.label, LABEL_WIDTH - (titleLeft - MARGIN) - 10, 12), row.status.tone);
            parts.push(word.markup);
            after += word.width + 8;
        }

        if (row.detail && after < MARGIN + LABEL_WIDTH - 24) {
            parts.push(
                text(after, second, fit(row.detail, MARGIN + LABEL_WIDTH - after, 12), {
                    size: 12,
                    fill: zinc[500],
                }),
            );
        }

        if (span) {
            const barTop = rowTop + 10;

            parts.push(`<rect x="${barLeft}" y="${barTop}" width="${barWidth}" height="${BAR_HEIGHT}" rx="${BAR_HEIGHT / 2}" fill="${zinc[200]}" opacity="0.7"/>`);

            for (const segment of row.segments) {
                const placed = placeSegment(span, segment.from, segment.to);
                const segmentX = barLeft + (placed.left / 100) * barWidth;
                const segmentWidth = Math.max(2, (placed.width / 100) * barWidth);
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
                parts.push(`<circle cx="${x(row.marker.at)}" cy="${barTop + BAR_HEIGHT / 2}" r="5" fill="${toneDot[row.marker.tone]}" stroke="#ffffff" stroke-width="2"/>`);
            }
        }

        if (row.caption) {
            parts.push(
                text(barLeft, second + 1, fit(row.caption, barWidth, 11), {
                    size: 11,
                    fill: zinc[500],
                }),
            );
        }

        parts.push(`<line x1="${MARGIN}" y1="${rowTop + ROW_HEIGHT - 0.5}" x2="${WIDTH - MARGIN}" y2="${rowTop + ROW_HEIGHT - 0.5}" stroke="${zinc[100]}"/>`);
    });

    if (rows.length === 0) {
        parts.push(
            text(MARGIN, top + AXIS_HEIGHT + 26, empty, {
                size: 12,
                fill: zinc[500],
                italic: true,
            }),
        );
    }

    return svgDocument({
        width: WIDTH,
        height,
        title: title.title,
        description,
        body: parts.join(''),
    });
}

const utc = (at: string) => `${formatClock(at, { timeZone: 'UTC' })} UTC`;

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
                    caption: `No entry was in progress from ${utc(item.from)} to ${utc(item.to)}.`,
                    muted: true,
                },
            ];
        }

        if (item.type === 'run') {
            return item.events.map((event) => ({
                key: `${item.key}:${event.seq}`,
                depth: 0,
                title: eventWords[event.kind] ?? event.kind,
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

export type Chart = Parameters<typeof chartSvg>[0];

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

/** The run's timeline as a standalone SVG document. */
export function timelineSvg(detail: RunDetail, now: number, title: Heading): string {
    return chartSvg(timelineChart(detail, now, title));
}

/** The attempt tree as a standalone SVG document. */
export function attemptTreeSvg(tree: AttemptTree, readAt: string, title: Heading): string {
    return chartSvg(attemptTreeChart(tree, readAt, title));
}

/**
 * A chart for paper: images of at most `size` rows each, every one with the axis, so a long chart breaks between
 * images instead of through a row. Untitled, because the report titles the section.
 */
export function chartPages(chart: Chart, size = 16): string[] {
    if (chart.rows.length <= size) return [chartSvg({ ...chart, headed: false })];

    const pages: string[] = [];

    for (let first = 0; first < chart.rows.length; first += size) {
        pages.push(
            chartSvg({
                ...chart,
                rows: chart.rows.slice(first, first + size),
                headed: false,
            }),
        );
    }

    return pages;
}
