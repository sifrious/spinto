import { memo, useId, useMemo } from 'react';
import { round } from '../core/geometry';
import { sample } from '../core/motion';
import { unknownTargets } from '../core/validate';
import { FieldFrame, HatchPattern, dashOf, safeId } from './FieldFrame';
import { markClass, markStyle, selectable } from './marks';
import type { FieldProps } from './NetworkField';
import { type TimelineInput, layoutTimeline } from './timelineLayout';

export interface TimelineFieldProps extends FieldProps {
    input: TimelineInput;
    /** A moment in the recorded times (ms since the epoch). The timeline shows the run as it stood then. */
    cursor?: number;
}

/** Intervals in lanes on a real time axis, with gaps that are never bridged and an optional replay cursor. */
export const TimelineField = memo(function TimelineField({ input, cursor, title, description, selected = null, onSelect, changed, motion = null, at, reducedMotion = false, dark }: TimelineFieldProps) {
    const layout = useMemo(() => layoutTimeline(input, cursor), [input, cursor]);
    const hatch = safeId(useId());
    const targets = useMemo(() => new Set(layout.order), [layout]);
    const issues = [...layout.issues, ...unknownTargets(targets, motion)];
    const state = sample(motion, at ?? motion?.length ?? 0, { reducedMotion });
    const evidence = [...input.intervals.map((interval) => interval.evidence), ...(input.markers ?? []).map((marker) => marker.evidence), ...((input.gaps ?? []).length > 0 ? (['notRecorded'] as const) : [])].filter(
        (value) => value !== undefined,
    );
    const lanesById = new Map(input.lanes.map((lane) => [lane.id, lane.label]));

    return (
        <FieldFrame
            kind="timeline"
            title={title}
            description={description}
            issues={issues}
            items={layout.intervals.map(({ interval }) => ({ id: interval.id, label: `${lanesById.get(interval.lane)}: ${interval.label ?? interval.id}`, evidence: interval.evidence }))}
            evidence={evidence}
            basis={motion?.basis ?? (cursor !== undefined ? 'observed' : null)}
            speed={motion?.speed}
            dark={dark}
        >
            <svg className="viz-svg" width={layout.width} height={layout.height} viewBox={`0 0 ${layout.width} ${layout.height}`} role={onSelect ? 'group' : 'img'} aria-label={title}>
                <HatchPattern id={hatch} />
                {layout.lanes.map(({ lane, y }) => (
                    <g key={lane.id} style={markStyle(state(lane.id))}>
                        <text className="viz-label" x={20} y={round(y + 21)}>
                            {lane.label.length > 24 ? `${lane.label.slice(0, 23)}…` : lane.label}
                            <title>{lane.label}</title>
                        </text>
                        <path className="viz-rule" d={`M${layout.left} ${round(y + 34)}H${layout.right}`} />
                    </g>
                ))}
                <path className="viz-rule" d={`M${layout.left} ${layout.top}V${layout.bottom}`} />
                {layout.ticks.map((tick) => (
                    <g key={tick.x}>
                        <path className="viz-rule" d={`M${round(tick.x)} ${layout.bottom}v6`} />
                        <text className="viz-note" x={round(tick.x)} y={layout.bottom + 22} textAnchor="middle">
                            {tick.label}
                        </text>
                    </g>
                ))}
                {layout.gaps.map(({ gap, x, width }) => (
                    <g key={gap.id} data-id={gap.id} style={markStyle(state(gap.id))}>
                        <rect x={round(x)} y={layout.top} width={round(width)} height={layout.bottom - layout.top} fill={`url(#${hatch})`} />
                        <text className="viz-note" x={round(x + width / 2)} y={layout.top - 8} textAnchor="middle">
                            {gap.label}
                        </text>
                    </g>
                ))}
                {layout.intervals.map(({ interval, x, width, y, open }) => {
                    const isSelected = interval.id === selected;
                    const hollow = interval.evidence === 'scheduled' || interval.evidence === 'unknown';

                    return (
                        <g
                            key={interval.id}
                            data-id={interval.id}
                            className={markClass(interval.tone ?? 'neutral', { selected: isSelected, changed: !reducedMotion && !!changed?.has(interval.id) })}
                            style={markStyle(state(interval.id))}
                            {...selectable(interval.id, `${lanesById.get(interval.lane)}: ${interval.label ?? interval.id}`, onSelect, isSelected)}
                        >
                            <rect className={`viz-bar${hollow ? ' is-hollow' : ''}`} x={round(x)} y={round(y)} width={round(width)} height={14} rx={3} strokeDasharray={dashOf(interval.evidence)} />
                            {open && <path className="viz-marker-line" d={`M${round(x + width)} ${round(y - 3)}v20`} strokeDasharray="2 2" />}
                            {isSelected && <rect className="viz-box" x={round(x - 3)} y={round(y - 3)} width={round(width + 6)} height={20} rx={5} fill="none" />}
                            {interval.label && width > interval.label.length * 6.8 + 12 && (
                                <text className="viz-note" style={{ fill: hollow ? 'var(--viz-ink)' : 'var(--viz-card)' }} x={round(x + 6)} y={round(y + 11)}>
                                    {interval.label}
                                </text>
                            )}
                        </g>
                    );
                })}
                {layout.markers.map(({ marker, x, top, bottom, labelY, anchor }) => (
                    <g key={marker.id} data-id={marker.id} className={markClass(marker.tone, {})} style={markStyle(state(marker.id))}>
                        <path className="viz-marker-line" d={`M${round(x)} ${round(top)}V${round(bottom)}`} strokeDasharray={dashOf(marker.evidence)} />
                        {labelY > layout.bottom + 38 && <path className="viz-marker-line" d={`M${round(x)} ${layout.bottom + 26}V${labelY - 11}`} strokeDasharray="1 2" />}
                        <text className="viz-note" style={marker.tone ? { fill: 'var(--viz-tone)' } : undefined} x={round(x)} y={labelY} textAnchor={anchor}>
                            {marker.label}
                        </text>
                    </g>
                ))}
                {cursor !== undefined && cursor >= layout.start && (
                    <path className="viz-cursor" d={`M${round(layout.x(Math.min(cursor, layout.end)))} ${layout.top - 10}V${layout.bottom + 6}`} />
                )}
            </svg>
        </FieldFrame>
    );
});
