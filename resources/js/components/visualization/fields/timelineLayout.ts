import type { Tone } from '../../../contracts/spinto';
import type { EvidenceClass } from '../core/evidence';
import { textWidth } from '../core/geometry';
import { type Issue, backwardsIntervals, duplicateIds, overLimit } from '../core/validate';

/**
 * Lanes of intervals on one real time axis: an entry from when it was reached to when it finished, a sleep up to its
 * scheduled wake, a worker from start to kill. Gaps mark stretches nobody recorded, and they are never bridged.
 *
 * Times are milliseconds since the epoch. `at` cuts every lane at one moment, which is how the same layout replays a
 * run: what hadn't started by then isn't drawn, and what was still going stops at the cursor.
 */

export interface TimelineLane {
    id: string;
    label: string;
}

export interface TimelineInterval {
    id: string;
    lane: string;
    from: number;
    /** null while it is still going. It is drawn to `now` and marked as not finished. */
    to: number | null;
    label?: string;
    tone?: Tone | 'accent';
    evidence?: EvidenceClass;
}

export interface TimelineMarker {
    id: string;
    at: number;
    label: string;
    /** Limits the marker to one lane; without it the marker crosses every lane. */
    lane?: string;
    tone?: Tone | 'accent';
    evidence?: EvidenceClass;
}

export interface TimelineGap {
    id: string;
    from: number;
    to: number;
    label: string;
}

export interface TimelineInput {
    lanes: TimelineLane[];
    intervals: TimelineInterval[];
    markers?: TimelineMarker[];
    gaps?: TimelineGap[];
    /** The time open intervals run to. */
    now: number;
    width?: number;
}

export interface TimelineLayout {
    lanes: { lane: TimelineLane; y: number }[];
    intervals: { interval: TimelineInterval; x: number; width: number; y: number; open: boolean }[];
    /** `labelY` and `anchor` keep marker labels apart: a label that would touch another moves down a row. */
    markers: { marker: TimelineMarker; x: number; top: number; bottom: number; labelY: number; anchor: 'start' | 'middle' | 'end' }[];
    gaps: { gap: TimelineGap; x: number; width: number }[];
    ticks: { x: number; label: string }[];
    start: number;
    end: number;
    left: number;
    right: number;
    top: number;
    bottom: number;
    width: number;
    height: number;
    x: (time: number) => number;
    order: string[];
    issues: Issue[];
}

export const TIMELINE_LANE_LIMIT = 60;
const LABEL_COLUMN = 168;
const LANE = 34;
const BAR = 14;
const PADDING = 20;
const AXIS = 40;
const MARKER_ROW = 16;
const MARKER_GAP = 10;

/** Puts each marker label on the first row where it clears the labels already there, in time order. */
function labelRows(markers: TimelineMarker[], x: (time: number) => number, left: number, right: number) {
    const ends: number[] = [];
    const rows = new Map<string, { row: number; anchor: 'start' | 'middle' | 'end' }>();

    for (const marker of [...markers].sort((a, b) => a.at - b.at || a.id.localeCompare(b.id))) {
        const at = x(marker.at);
        const width = textWidth(marker.label, 11, true);
        const anchor = at > right - width / 2 ? 'end' : at < left + width / 2 ? 'start' : 'middle';
        const from = anchor === 'start' ? at : anchor === 'end' ? at - width : at - width / 2;
        let row = ends.findIndex((end) => end + MARKER_GAP <= from);

        if (row === -1) row = ends.push(0) - 1;
        ends[row] = from + width;
        rows.set(marker.id, { row, anchor });
    }

    return rows;
}

export function layoutTimeline(input: TimelineInput, at?: number): TimelineLayout {
    const { lanes, intervals, markers = [], gaps = [], now, width = 960 } = input;
    const laneIds = new Set(lanes.map((lane) => lane.id));
    const issues: Issue[] = [
        ...duplicateIds(lanes, 'lanes'),
        ...duplicateIds([...intervals, ...markers, ...gaps], 'marks'),
        ...backwardsIntervals(intervals, 'intervals'),
        ...backwardsIntervals(gaps, 'gaps'),
        ...intervals.flatMap((interval, index) => (laneIds.has(interval.lane) ? [] : [{ code: 'VIZ_LANE_UNKNOWN', path: `intervals[${index}].lane`, message: `There is no lane called ${interval.lane}.` }])),
        ...overLimit(lanes.length, TIMELINE_LANE_LIMIT, 'lanes', 'lanes'),
    ];

    const empty = { lanes: [], intervals: [], markers: [], gaps: [], ticks: [], start: 0, end: 0, left: 0, right: 0, top: 0, bottom: 0, width: 0, height: 0, x: () => 0, order: [] };

    if (issues.length > 0 || lanes.length === 0) return { ...empty, issues };

    const times = [...intervals.flatMap((interval) => [interval.from, interval.to ?? now]), ...markers.map((marker) => marker.at), ...gaps.flatMap((gap) => [gap.from, gap.to])];
    const start = Math.min(...times);
    const end = Math.max(start + 1, ...times);
    const left = PADDING + LABEL_COLUMN;
    const right = width - PADDING;
    const top = PADDING + 8;
    const bottom = top + lanes.length * LANE;
    const x = (time: number) => left + ((time - start) / (end - start)) * (right - left);
    const laneY = new Map(lanes.map((lane, index) => [lane.id, top + index * LANE]));
    const cut = at ?? Number.POSITIVE_INFINITY;

    const placedIntervals = intervals
        .filter((interval) => interval.from <= cut)
        .map((interval) => {
            const finish = Math.min(interval.to ?? now, cut);

            return { interval, x: x(interval.from), width: Math.max(2, x(finish) - x(interval.from)), y: laneY.get(interval.lane)! + (LANE - BAR) / 2, open: interval.to === null || interval.to > cut };
        });

    // Rows come from every marker, not only those before the cursor, so a label never jumps while a run replays.
    const labels = labelRows(markers, x, left, right);
    const placedMarkers = markers
        .filter((marker) => marker.at <= cut)
        .map((marker) => {
            const laneTop = marker.lane ? laneY.get(marker.lane) : undefined;
            const label = labels.get(marker.id)!;

            return { marker, x: x(marker.at), top: laneTop ?? top - 6, bottom: laneTop !== undefined ? laneTop + LANE : bottom, labelY: bottom + 38 + label.row * MARKER_ROW, anchor: label.anchor };
        });
    const rows = markers.length === 0 ? 0 : Math.max(...[...labels.values()].map((label) => label.row)) + 1;

    const placedGaps = gaps.filter((gap) => gap.from <= cut).map((gap) => ({ gap, x: x(gap.from), width: Math.max(2, x(Math.min(gap.to, cut)) - x(gap.from)) }));
    const step = tickStep(end - start);
    const ticks: TimelineLayout['ticks'] = [];

    for (let offset = 0; offset <= end - start + 1; offset += step) ticks.push({ x: x(start + offset), label: offsetLabel(offset) });

    return {
        lanes: lanes.map((lane) => ({ lane, y: laneY.get(lane.id)! })),
        intervals: placedIntervals,
        markers: placedMarkers,
        gaps: placedGaps,
        ticks,
        start,
        end,
        left,
        right,
        top,
        bottom,
        width,
        height: bottom + AXIS + PADDING + rows * MARKER_ROW,
        x,
        order: [...lanes.map((lane) => lane.id), ...intervals.map((interval) => interval.id), ...markers.map((marker) => marker.id), ...gaps.map((gap) => gap.id)],
        issues: [],
    };
}

/** A round step that gives four to eight ticks: 1, 2 or 5 times a power of ten, in milliseconds. */
export function tickStep(span: number): number {
    const rough = span / 6;
    const power = Math.pow(10, Math.floor(Math.log10(Math.max(rough, 1))));

    for (const factor of [1, 2, 5, 10]) {
        if (power * factor >= rough) return power * factor;
    }

    return power * 10;
}

export function offsetLabel(ms: number): string {
    if (ms === 0) return '0';
    if (ms < 1000) return `+${ms}ms`;
    if (ms < 120_000) return `+${Number((ms / 1000).toFixed(1))}s`;
    if (ms < 7_200_000) return `+${Number((ms / 60_000).toFixed(1))}m`;

    return `+${Number((ms / 3_600_000).toFixed(1))}h`;
}
