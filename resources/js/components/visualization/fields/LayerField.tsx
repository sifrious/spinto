import { memo, useMemo } from 'react';
import { round } from '../core/geometry';
import { sample } from '../core/motion';
import { unknownTargets } from '../core/validate';
import { FieldFrame, dashOf } from './FieldFrame';
import { Line, markClass, markStyle, selectable } from './marks';
import type { FieldProps } from './NetworkField';
import { type LayerInput, layoutLayers } from './layerLayout';

/** Columns of things with links between neighbouring columns; pulses can travel the links in sequence. */
export const LayerField = memo(function LayerField({ input, title, description, selected = null, onSelect, changed, motion = null, at, reducedMotion = false, dark }: FieldProps & { input: LayerInput }) {
    const layout = useMemo(() => layoutLayers(input), [input]);
    const targets = useMemo(() => new Set([...layout.order, ...layout.links.map((link) => link.id)]), [layout]);
    const issues = [...layout.issues, ...unknownTargets(targets, motion)];
    const state = sample(motion, at ?? motion?.length ?? 0, { reducedMotion });
    const layerOf = new Map(input.layers.map((layer) => [layer.id, layer.label]));

    return (
        <FieldFrame
            kind="layers"
            title={title}
            description={description}
            issues={issues}
            items={layout.members.map((placed) => ({ id: placed.member.id, label: `${layerOf.get(placed.layer)}: ${placed.member.label ?? placed.member.id}` }))}
            evidence={input.links.map((link) => link.evidence).filter((value) => value !== undefined)}
            basis={motion?.basis ?? null}
            speed={motion?.speed}
            dark={dark}
        >
            <svg className="viz-svg" width={layout.width} height={layout.height} viewBox={`0 0 ${layout.width} ${layout.height}`} role={onSelect ? 'group' : 'img'} aria-label={title}>
                {layout.headers.map((header) => (
                    <text key={header.id} className="viz-note viz-caps" x={round(header.x)} y={24} textAnchor="middle" style={markStyle(state(header.id))}>
                        {header.label}
                    </text>
                ))}
                {layout.links.map((placed) => (
                    <g key={placed.id} data-id={placed.id}>
                        <Line points={placed.points} state={state(placed.id)} dash={dashOf(placed.link.evidence)} arrow={false} className="viz-synapse" selected={selected !== null && (placed.link.from === selected || placed.link.to === selected)} />
                    </g>
                ))}
                {layout.members.map((placed) => {
                    const { member } = placed;
                    const isSelected = member.id === selected;

                    return (
                        <g
                            key={member.id}
                            data-id={member.id}
                            className={markClass(member.tone, { selected: isSelected, changed: !reducedMotion && !!changed?.has(member.id) })}
                            style={markStyle(state(member.id))}
                            {...selectable(member.id, member.label ?? member.id, onSelect, isSelected)}
                        >
                            {member.label ? (
                                <>
                                    <rect className="viz-box" x={round(placed.x)} y={round(placed.y)} width={round(placed.width)} height={placed.height} rx={6} />
                                    {member.tone && <rect className="viz-stripe" x={round(placed.x + 1)} y={round(placed.y + 6)} width={3} height={placed.height - 12} rx={1.5} />}
                                    <text className="viz-note" style={{ fill: 'var(--viz-ink)' }} x={round(placed.x + 14)} y={round(placed.y + placed.height / 2 + 4)}>
                                        {member.label}
                                    </text>
                                </>
                            ) : (
                                <circle className="viz-neuron viz-box" cx={round(placed.x + placed.width / 2)} cy={round(placed.y + placed.height / 2)} r={placed.width / 2} />
                            )}
                        </g>
                    );
                })}
            </svg>
        </FieldFrame>
    );
});
