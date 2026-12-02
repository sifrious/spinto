import { memo, useId, useMemo } from 'react';
import { round } from '../core/geometry';
import { type Motion, sample } from '../core/motion';
import { unknownTargets } from '../core/validate';
import { FieldFrame, HatchPattern, dashOf, safeId } from './FieldFrame';
import { Line, LineLabel, markClass, markStyle, selectable } from './marks';
import { type NetworkInput, layoutNetwork } from './networkLayout';

export interface FieldProps {
    title: string;
    description: string;
    selected?: string | null;
    onSelect?: (id: string) => void;
    /** Ids whose records changed on the last refresh. They are emphasised once, unless motion is reduced. */
    changed?: ReadonlySet<string>;
    motion?: Motion | null;
    /** Milliseconds into the motion. Without it the view shows its settled frame. */
    at?: number;
    reducedMotion?: boolean;
    dark?: boolean;
}

/** Things and the relationships between them, laid out by rank or by fixed cells, with routed connectors. */
export const NetworkField = memo(function NetworkField({ input, title, description, selected = null, onSelect, changed, motion = null, at, reducedMotion = false, dark }: FieldProps & { input: NetworkInput }) {
    const layout = useMemo(() => layoutNetwork(input), [input]);
    const hatch = safeId(useId());
    const targets = useMemo(() => new Set([...layout.order, ...layout.edges.map((edge) => edge.id), ...layout.groups.map((group) => group.group.id)]), [layout]);
    const issues = [...layout.issues, ...unknownTargets(targets, motion)];
    const state = sample(motion, at ?? motion?.length ?? 0, { reducedMotion });
    const labels = new Map(input.nodes.map((node) => [node.id, node]));
    const evidence = [...input.nodes.map((node) => node.evidence), ...input.edges.map((edge) => edge.evidence)].filter((value) => value !== undefined);

    return (
        <FieldFrame
            kind="network"
            title={title}
            description={description}
            issues={issues}
            items={layout.order.map((id) => ({ id, label: [labels.get(id)!.label, labels.get(id)!.note].filter(Boolean).join(', '), evidence: labels.get(id)!.evidence }))}
            evidence={evidence}
            basis={motion?.basis ?? null}
            speed={motion?.speed}
            dark={dark}
        >
            <svg className="viz-svg" width={layout.width} height={layout.height} viewBox={`0 0 ${layout.width} ${layout.height}`} role={onSelect ? 'group' : 'img'} aria-label={title}>
                <HatchPattern id={hatch} />
                {layout.groups.map((placed) => (
                    <g key={placed.group.id} className="viz-mark" style={markStyle(state(placed.group.id))} data-id={placed.group.id}>
                        <rect className="viz-rule" x={round(placed.x)} y={round(placed.y)} width={round(placed.width)} height={round(placed.height)} rx={12} strokeDasharray="3 4" />
                        <text className="viz-note viz-caps" x={round(placed.x + 12)} y={round(placed.y + 14)}>
                            {placed.group.label}
                        </text>
                    </g>
                ))}
                {layout.edges.map((placed) => {
                    const touches = selected !== null && (placed.edge.from === selected || placed.edge.to === selected);
                    const width = placed.edge.weight && placed.edge.weight > 1 ? round(1.25 + Math.min(3, Math.log2(placed.edge.weight))) : undefined;

                    return (
                        <g key={placed.id} data-id={placed.id}>
                            <Line points={placed.points} state={state(placed.id)} dash={dashOf(placed.edge.evidence)} tone={placed.edge.tone} width={width} selected={touches} className={placed.edge.ghost ? 'viz-edge is-ghost' : undefined} />
                            {placed.labelAt && placed.edge.label && state(placed.id).progress >= 0.98 && <LineLabel at={placed.labelAt} text={placed.edge.label} />}
                        </g>
                    );
                })}
                {layout.nodes.map(({ node, x, y, width, height }) => {
                    const isSelected = node.id === selected;
                    const dash = dashOf(node.ghost ? (node.evidence ?? 'unknown') : node.evidence);
                    const hatched = node.evidence === 'notRecorded';
                    const cx = round(x + width / 2);

                    return (
                        <g
                            key={node.id}
                            data-id={node.id}
                            className={markClass(node.tone, { selected: isSelected, ghost: !!node.ghost, changed: !reducedMotion && !!changed?.has(node.id) })}
                            style={markStyle(state(node.id))}
                            {...selectable(node.id, [node.label, node.note].filter(Boolean).join(', '), onSelect, isSelected)}
                        >
                            <rect className="viz-box" x={round(x)} y={round(y)} width={width} height={height} rx={8} strokeDasharray={dash} fill={hatched ? `url(#${hatch})` : undefined} />
                            {node.tone && !node.ghost && <rect className="viz-stripe" x={round(x + 1)} y={round(y + 8)} width={3} height={height - 16} rx={1.5} />}
                            <text className={node.code ? 'viz-label viz-code' : 'viz-label'} x={cx} y={round(node.note ? y + 23 : y + height / 2 + 4.5)} textAnchor="middle">
                                {node.label}
                            </text>
                            {node.note && (
                                <text className="viz-note" x={cx} y={round(y + 41)} textAnchor="middle">
                                    {node.note}
                                </text>
                            )}
                            {node.badge && (
                                <g>
                                    <rect className="viz-badge" x={round(x + width - 14 - node.badge.length * 3.4)} y={round(y - 9)} width={round(node.badge.length * 6.8 + 12)} height={18} rx={9} />
                                    <text className="viz-badge-text" x={round(x + width - 8)} y={round(y + 4)} textAnchor="middle">
                                        {node.badge}
                                    </text>
                                </g>
                            )}
                        </g>
                    );
                })}
            </svg>
        </FieldFrame>
    );
});
