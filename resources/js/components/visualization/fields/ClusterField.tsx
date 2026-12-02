import { memo, useMemo } from 'react';
import { round } from '../core/geometry';
import { sample } from '../core/motion';
import { unknownTargets } from '../core/validate';
import { FieldFrame, dashOf } from './FieldFrame';
import { Line, LineLabel, markClass, markStyle, selectable } from './marks';
import type { FieldProps } from './NetworkField';
import { type ClusterInput, layoutClusters } from './clusterLayout';

/**
 * Groups of many members as clusters of dots. A cluster is selectable as a whole; its members are listed for screen
 * readers and named in each dot's tooltip. While a cluster is being revealed its dots fill in from the centre out.
 */
export const ClusterField = memo(function ClusterField({ input, title, description, selected = null, onSelect, changed, motion = null, at, reducedMotion = false, dark }: FieldProps & { input: ClusterInput }) {
    const layout = useMemo(() => layoutClusters(input), [input]);
    const targets = useMemo(() => new Set([...layout.order, ...layout.bridges.map((bridge) => bridge.id)]), [layout]);
    const issues = [...layout.issues, ...unknownTargets(targets, motion)];
    const state = sample(motion, at ?? motion?.length ?? 0, { reducedMotion });
    const evidence = [...input.clusters.map((cluster) => cluster.evidence), ...(input.bridges ?? []).map((bridge) => bridge.evidence)].filter((value) => value !== undefined);

    return (
        <FieldFrame
            kind="clusters"
            title={title}
            description={description}
            issues={issues}
            items={layout.clusters.map(({ cluster }) => ({ id: cluster.id, label: `${cluster.label}: ${cluster.note ?? `${cluster.members.length}`}`, evidence: cluster.evidence }))}
            evidence={evidence}
            basis={motion?.basis ?? null}
            speed={motion?.speed}
            dark={dark}
        >
            <svg className="viz-svg" width={layout.width} height={layout.height} viewBox={`0 0 ${layout.width} ${layout.height}`} role={onSelect ? 'group' : 'img'} aria-label={title}>
                {layout.bridges.map((placed) => (
                    <g key={placed.id} data-id={placed.id}>
                        <Line points={placed.points} state={state(placed.id)} dash={dashOf(placed.bridge.evidence)} tone="accent" />
                        {placed.bridge.label && state(placed.id).progress >= 0.98 && <LineLabel at={placed.labelAt} text={placed.bridge.label} />}
                    </g>
                ))}
                {layout.clusters.map(({ cluster, centre, radius, dots, mesh, labelY }) => {
                    const mark = state(cluster.id);
                    const shown = Math.ceil(mark.visible * dots.length);
                    const isSelected = cluster.id === selected;

                    return (
                        <g
                            key={cluster.id}
                            data-id={cluster.id}
                            className={markClass(cluster.tone, { selected: isSelected, changed: !reducedMotion && !!changed?.has(cluster.id) })}
                            style={markStyle({ ...mark, visible: 1 })}
                            {...selectable(cluster.id, `${cluster.label}, ${cluster.note ?? `${cluster.members.length}`}`, onSelect, isSelected)}
                        >
                            <circle className="viz-cluster-ring" cx={round(centre[0])} cy={round(centre[1])} r={round(radius + 6)} />
                            <path
                                className="viz-mesh"
                                d={mesh
                                    .filter(([a, b]) => a < shown && b < shown)
                                    .map(([a, b]) => `M${round(dots[a]![0])} ${round(dots[a]![1])}L${round(dots[b]![0])} ${round(dots[b]![1])}`)
                                    .join('')}
                                strokeDasharray={dashOf(cluster.evidence)}
                            />
                            {dots.slice(0, shown).map((dot, index) => (
                                <circle key={cluster.members[index]!.id} className="viz-cluster-dot" cx={round(dot[0])} cy={round(dot[1])} r={3.25}>
                                    <title>{cluster.members[index]!.label}</title>
                                </circle>
                            ))}
                            <text className="viz-label" x={round(centre[0])} y={round(labelY)} textAnchor="middle" opacity={mark.visible < 1 ? round(mark.visible * 100) / 100 : undefined}>
                                {cluster.label}
                            </text>
                            {cluster.note && (
                                <text className="viz-note" x={round(centre[0])} y={round(labelY + 17)} textAnchor="middle" opacity={mark.visible < 1 ? round(mark.visible * 100) / 100 : undefined}>
                                    {cluster.note}
                                </text>
                            )}
                        </g>
                    );
                })}
            </svg>
        </FieldFrame>
    );
});
