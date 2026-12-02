import type { CSSProperties, KeyboardEvent } from 'react';
import type { Tone } from '../../../contracts/spinto';
import { arrowhead, pathOf, type Point, pointAt, prefixOf, round } from '../core/geometry';
import type { MarkState } from '../core/motion';

/** Props a mark needs to be selectable by pointer and keyboard. */
export function selectable(id: string, label: string, onSelect: ((id: string) => void) | undefined, selected: boolean) {
    if (!onSelect) return {};

    return {
        role: 'button',
        tabIndex: 0,
        'aria-label': label,
        'aria-pressed': selected,
        onClick: () => onSelect(id),
        onKeyDown: (event: KeyboardEvent<SVGGElement>) => {
            if (event.key === 'Enter' || event.key === ' ') {
                event.preventDefault();
                onSelect(id);
            }
        },
    } as const;
}

export function markClass(tone: Tone | 'accent' | undefined, flags: Record<string, boolean>): string {
    return ['viz-mark', tone ? `viz-tone-${tone}` : '', ...Object.entries(flags).filter(([, on]) => on).map(([flag]) => `is-${flag}`)].filter(Boolean).join(' ');
}

export function markStyle(state: MarkState): CSSProperties | undefined {
    const style: Record<string, number | string> = {};

    if (state.visible < 1) style.opacity = round(state.visible * 100) / 100;
    if (state.emphasis > 0.01) style['--viz-emph'] = round(state.emphasis * 100) / 100;

    return Object.keys(style).length > 0 ? (style as CSSProperties) : undefined;
}

export interface LineProps {
    points: Point[];
    state: MarkState;
    dash?: string;
    tone?: Tone | 'accent';
    width?: number;
    arrow?: boolean;
    className?: string;
    selected?: boolean;
}

/** A line that can be traced part-way and carry a pulse, with an arrowhead once it is fully drawn. */
export function Line({ points, state, dash, tone, width, arrow = true, className = 'viz-edge', selected = false }: LineProps) {
    const toneClass = tone ? ` viz-tone-${tone}` : '';
    const drawn = state.progress >= 1 ? points : prefixOf(points, state.progress);
    const pulse = state.travelling !== null ? pointAt(points, state.travelling) : null;

    return (
        <g opacity={state.visible < 1 ? round(state.visible * 100) / 100 : undefined}>
            {drawn.length > 1 && (
                <path className={`${className}${toneClass}${selected ? ' is-selected' : ''}`} d={pathOf(drawn)} strokeDasharray={dash} strokeWidth={width} />
            )}
            {arrow && state.progress >= 0.98 && <path className={`viz-arrow${toneClass}`} d={arrowhead(points)} />}
            {pulse && <circle className={`viz-pulse${toneClass}`} cx={round(pulse[0])} cy={round(pulse[1])} r={3.5} />}
        </g>
    );
}

/** A label on a line, over a patch of background so the line doesn't run through it. */
export function LineLabel({ at, text }: { at: Point; text: string }) {
    const width = text.length * 6.9 + 12;

    return (
        <g>
            <rect className="viz-labelbg" x={round(at[0] - width / 2)} y={round(at[1] - 9)} width={round(width)} height={18} rx={4} />
            <text className="viz-note" x={round(at[0])} y={round(at[1] + 4)} textAnchor="middle">
                {text}
            </text>
        </g>
    );
}
